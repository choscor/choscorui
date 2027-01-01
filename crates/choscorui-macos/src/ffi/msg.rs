use super::block::Block;
use super::class::{AnyClass, AnyProtocol, ClassType, IsA, Obj, Receiver, Sel};
use super::encode::Bool;
use super::encode::Encode;
use super::geometry::{CGAffineTransform, NSPoint, NSRange, NSRect, NSSize};
use super::media::CMTime;
use super::metal::{MTLClearColor, MTLOrigin, MTLRegion, MTLScissorRect, MTLSize, MTLViewport};
use super::quartz::CAFrameRateRange;
use super::retained::Retained;
use super::runtime;
use super::sdk::ffi_struct;
use crate::Error;
use std::ffi::{CStr, c_char};
use std::marker::PhantomData;
use std::ptr::NonNull;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Kind {
    Instance,
    Class,
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Ownership {
    Value,
    Owned,
    Borrowed,
    Retains,
    Shared,
}

pub(crate) struct Msg<C, A, R> {
    selector: &'static CStr,
    kind: Kind,
    _types: PhantomData<fn(&C, A) -> R>,
}

impl<C, A, R> Msg<C, A, R> {
    pub(crate) const fn instance(selector: &'static CStr) -> Self {
        Self {
            selector,
            kind: Kind::Instance,
            _types: PhantomData,
        }
    }

    pub(crate) const fn class(selector: &'static CStr) -> Self {
        Self {
            selector,
            kind: Kind::Class,
            _types: PhantomData,
        }
    }

    pub(crate) fn selector(&self) -> Sel {
        Sel::register(self.selector)
    }
}

impl<C: Receiver, A: Args, R: Ret> Msg<C, A, R> {
    pub(crate) fn send<'a>(&self, receiver: &'a Obj<C>, args: A::In<'a>) -> R::Out<'a> {
        debug_assert_eq!(self.kind, Kind::Instance, "{:?}", self.selector);
        R::out(A::invoke::<_, R>(
            receiver,
            Sel::register(self.selector),
            args,
        ))
    }
}

impl<C: ClassType, A: Args, R: ClassRet> Msg<C, A, R> {
    pub(crate) fn class_send<'a>(&self, args: A::In<'a>) -> Result<R::Out<'a>, Error> {
        self.class_send_to(C::class()?, args)
    }

    pub(in crate::ffi) fn class_send_to<'a>(
        &self,
        class: &'static AnyClass,
        args: A::In<'a>,
    ) -> Result<R::Out<'a>, Error> {
        debug_assert_eq!(self.kind, Kind::Class, "{:?}", self.selector);
        Ok(R::out(A::invoke::<_, R>(
            class,
            Sel::register(self.selector),
            args,
        )))
    }
}

impl<C: ClassType, A: Args, R: Ret> Msg<C, A, R> {
    pub(crate) fn super_send<'a>(
        &self,
        receiver: &'a Obj<C>,
        args: A::In<'a>,
    ) -> Result<R::Out<'a>, Error> {
        debug_assert_eq!(self.kind, Kind::Instance, "{:?}", self.selector);
        let target = ObjcSuper {
            receiver: NonNull::from(receiver.cast()),
            superclass: C::class()?,
        };
        Ok(R::out(A::invoke::<_, R>(
            &target,
            Sel::register(self.selector),
            args,
        )))
    }
}

impl<C: ClassType, A: Args> Msg<C, A, Autoreleased<C>> {
    pub(crate) fn subclass_send<'a, S: ClassType + IsA<C>>(
        &self,
        args: A::In<'a>,
    ) -> Result<Option<Retained<S>>, Error> {
        Ok(self
            .class_send_to(S::class()?, args)?
            .map(Retained::cast_owned))
    }
}

pub(crate) struct Init<X>(PhantomData<fn() -> X>);

impl<C: ClassType, A: Args> Msg<C, A, Init<C>> {
    pub(crate) fn init<'a, S: IsA<C>>(
        &self,
        receiver: Retained<S>,
        args: A::In<'a>,
    ) -> Option<Retained<S>> {
        debug_assert_eq!(self.kind, Kind::Instance, "{:?}", self.selector);
        let receiver = receiver.into_raw();
        let result = A::invoke::<_, Option<Retained<C>>>(
            receiver.cast::<Obj<C>>(),
            Sel::register(self.selector),
            args,
        );
        result.map(Retained::cast_owned)
    }
}

impl<X: ClassType> Encode for Init<X> {
    fn encode(out: &mut String) {
        out.push('@');
    }
}

pub(crate) trait Arg: 'static {
    type In<'a>;
    type Raw<'a>: Copy;
    fn raw<'a>(value: Self::In<'a>) -> Self::Raw<'a>;
}

pub(crate) trait Ret: 'static {
    type Raw<'a>;
    type Out<'a>;
    #[cfg(test)]
    const OWNERSHIP: Ownership;
    fn out<'a>(raw: Self::Raw<'a>) -> Self::Out<'a>;
}

pub(crate) trait ClassRet: Ret {}

macro_rules! plain_value {
    ($($ty:ty),* $(,)?) => {$(
        impl Arg for $ty {
            type In<'a> = $ty;
            type Raw<'a> = $ty;
            fn raw<'a>(value: Self::In<'a>) -> Self::Raw<'a> {
                value
            }
        }
        impl Ret for $ty {
            type Raw<'a> = $ty;
            type Out<'a> = $ty;
            #[cfg(test)]
            const OWNERSHIP: Ownership = Ownership::Value;
            fn out<'a>(raw: Self::Raw<'a>) -> Self::Out<'a> {
                raw
            }
        }
        impl ClassRet for $ty {}
    )*};
}

plain_value!(
    isize,
    usize,
    i16,
    u16,
    u32,
    f64,
    NSPoint,
    NSSize,
    NSRect,
    NSRange,
    CGAffineTransform,
    f32,
    MTLClearColor,
    MTLOrigin,
    MTLSize,
    MTLRegion,
    MTLScissorRect,
    MTLViewport,
    CAFrameRateRange,
    CMTime
);

impl Ret for () {
    type Raw<'a> = ();
    type Out<'a> = ();
    #[cfg(test)]
    const OWNERSHIP: Ownership = Ownership::Value;
    fn out<'a>(raw: Self::Raw<'a>) -> Self::Out<'a> {
        raw
    }
}
impl ClassRet for () {}

impl Arg for bool {
    type In<'a> = bool;
    type Raw<'a> = Bool;
    fn raw<'a>(value: Self::In<'a>) -> Self::Raw<'a> {
        Bool::new(value)
    }
}

impl Ret for bool {
    type Raw<'a> = Bool;
    type Out<'a> = bool;
    #[cfg(test)]
    const OWNERSHIP: Ownership = Ownership::Value;
    fn out<'a>(raw: Self::Raw<'a>) -> Self::Out<'a> {
        raw.get()
    }
}
impl ClassRet for bool {}

impl Encode for bool {
    fn encode(out: &mut String) {
        Bool::encode(out);
    }
}

impl<C: Receiver> Arg for &'static Obj<C> {
    type In<'a> = &'a Obj<C>;
    type Raw<'a> = &'a Obj<C>;
    fn raw<'a>(value: Self::In<'a>) -> Self::Raw<'a> {
        value
    }
}

impl<C: Receiver> Arg for Option<&'static Obj<C>> {
    type In<'a> = Option<&'a Obj<C>>;
    type Raw<'a> = Option<&'a Obj<C>>;
    fn raw<'a>(value: Self::In<'a>) -> Self::Raw<'a> {
        value
    }
}

impl<C: Receiver> Ret for Option<&'static Obj<C>> {
    type Raw<'a> = Option<&'a Obj<C>>;
    type Out<'a> = Option<&'a Obj<C>>;
    #[cfg(test)]
    const OWNERSHIP: Ownership = Ownership::Borrowed;
    fn out<'a>(raw: Self::Raw<'a>) -> Self::Out<'a> {
        raw
    }
}

impl<C: Receiver> Encode for Option<&Obj<C>> {
    fn encode(out: &mut String) {
        out.push('@');
    }
}

impl<C: Receiver> Ret for Option<Retained<C>> {
    type Raw<'a> = Option<Retained<C>>;
    type Out<'a> = Option<Retained<C>>;
    #[cfg(test)]
    const OWNERSHIP: Ownership = Ownership::Owned;
    fn out<'a>(raw: Self::Raw<'a>) -> Self::Out<'a> {
        raw
    }
}
impl<C: Receiver> ClassRet for Option<Retained<C>> {}

impl<C: Receiver> Encode for Option<Retained<C>> {
    fn encode(out: &mut String) {
        out.push('@');
    }
}

pub(crate) struct Autoreleased<C>(PhantomData<fn() -> C>);

impl<C: Receiver> Ret for Autoreleased<C> {
    type Raw<'a> = Option<&'a Obj<C>>;
    type Out<'a> = Option<Retained<C>>;
    #[cfg(test)]
    const OWNERSHIP: Ownership = Ownership::Retains;
    fn out<'a>(raw: Self::Raw<'a>) -> Self::Out<'a> {
        raw.map(Obj::retain)
    }
}
impl<C: Receiver> ClassRet for Autoreleased<C> {}

impl<C: Receiver> Encode for Autoreleased<C> {
    fn encode(out: &mut String) {
        out.push('@');
    }
}

pub(crate) struct Shared<C>(PhantomData<fn() -> C>);

impl<C: Receiver> Ret for Shared<C> {
    type Raw<'a> = Option<&'static Obj<C>>;
    type Out<'a> = Option<&'static Obj<C>>;
    #[cfg(test)]
    const OWNERSHIP: Ownership = Ownership::Shared;
    fn out<'a>(raw: Self::Raw<'a>) -> Self::Out<'a> {
        raw
    }
}
impl<C: Receiver> ClassRet for Shared<C> {}

impl<C: Receiver> Encode for Shared<C> {
    fn encode(out: &mut String) {
        out.push('@');
    }
}

impl Arg for &'static AnyClass {
    type In<'a> = &'static AnyClass;
    type Raw<'a> = &'static AnyClass;
    fn raw<'a>(value: Self::In<'a>) -> Self::Raw<'a> {
        value
    }
}

impl Arg for &'static AnyProtocol {
    type In<'a> = &'static AnyProtocol;
    type Raw<'a> = &'static AnyProtocol;
    fn raw<'a>(value: Self::In<'a>) -> Self::Raw<'a> {
        value
    }
}

impl<B: 'static> Arg for &'static Block<B> {
    type In<'a> = &'a Block<B>;
    type Raw<'a> = &'a Block<B>;
    fn raw<'a>(value: Self::In<'a>) -> Self::Raw<'a> {
        value
    }
}

impl<B: 'static> Arg for Option<&'static Block<B>> {
    type In<'a> = Option<&'a Block<B>>;
    type Raw<'a> = Option<&'a Block<B>>;
    fn raw<'a>(value: Self::In<'a>) -> Self::Raw<'a> {
        value
    }
}

impl Arg for &'static CStr {
    type In<'a> = &'a CStr;
    type Raw<'a> = *const c_char;
    fn raw<'a>(value: Self::In<'a>) -> Self::Raw<'a> {
        value.as_ptr()
    }
}

impl Encode for &CStr {
    fn encode(out: &mut String) {
        out.push('*');
    }
}

pub(crate) struct Utf8;

impl Ret for Utf8 {
    type Raw<'a> = *const c_char;
    type Out<'a> = *const c_char;
    #[cfg(test)]
    const OWNERSHIP: Ownership = Ownership::Value;
    fn out<'a>(raw: Self::Raw<'a>) -> Self::Out<'a> {
        raw
    }
}

impl Encode for Utf8 {
    fn encode(out: &mut String) {
        out.push('*');
    }
}

impl Arg for Sel {
    type In<'a> = Sel;
    type Raw<'a> = Sel;
    fn raw<'a>(value: Self::In<'a>) -> Self::Raw<'a> {
        value
    }
}

impl Arg for Option<Sel> {
    type In<'a> = Option<Sel>;
    type Raw<'a> = Option<Sel>;
    fn raw<'a>(value: Self::In<'a>) -> Self::Raw<'a> {
        value
    }
}

impl Encode for Option<Sel> {
    fn encode(out: &mut String) {
        out.push(':');
    }
}

impl<T: 'static> Arg for *const T {
    type In<'a> = *const T;
    type Raw<'a> = *const T;
    fn raw<'a>(value: Self::In<'a>) -> Self::Raw<'a> {
        value
    }
}

impl<T: 'static> Arg for *mut T {
    type In<'a> = *mut T;
    type Raw<'a> = *mut T;
    fn raw<'a>(value: Self::In<'a>) -> Self::Raw<'a> {
        value
    }
}

impl<T: 'static> Ret for *const T {
    type Raw<'a> = *const T;
    type Out<'a> = *const T;
    #[cfg(test)]
    const OWNERSHIP: Ownership = Ownership::Value;
    fn out<'a>(raw: Self::Raw<'a>) -> Self::Out<'a> {
        raw
    }
}

impl<T: Encode> Encode for *const T {
    fn encode(out: &mut String) {
        out.push('^');
        T::encode(out);
    }
}

impl<T: Encode> Encode for *mut T {
    fn encode(out: &mut String) {
        out.push('^');
        T::encode(out);
    }
}

pub(crate) trait Args: 'static {
    type In<'a>;
    #[cfg(test)]
    fn encode(out: &mut String);
    fn invoke<'a, Recv: Target, R: Ret>(
        receiver: Recv,
        selector: Sel,
        args: Self::In<'a>,
    ) -> R::Raw<'a>;
}

pub(crate) trait Target: Copy {
    const SUPER: bool;
}

impl<C> Target for &Obj<C> {
    const SUPER: bool = false;
}

impl<C> Target for NonNull<Obj<C>> {
    const SUPER: bool = false;
}

impl Target for &AnyClass {
    const SUPER: bool = false;
}

ffi_struct! {
    pub(crate) struct ObjcSuper = objc_super {
        receiver: NonNull<Obj<super::foundation::NSObject>>,
        superclass as super_class: &'static AnyClass,
    }
}

impl Target for &ObjcSuper {
    const SUPER: bool = true;
}

const fn struct_return<T>() -> bool {
    cfg!(target_arch = "x86_64") && std::mem::size_of::<T>() > 16
}

macro_rules! args_tuple {
    ($($arg:ident $index:tt),*) => {
        impl<$($arg: Arg + Encode),*> Args for ($($arg,)*) {
            type In<'a> = ($($arg::In<'a>,)*);

            #[cfg(test)]
            fn encode(_out: &mut String) {
                $(<$arg as Encode>::encode(_out);)*
            }

            fn invoke<'a, Recv: Target, R: Ret>(
                receiver: Recv,
                selector: Sel,
                _args: Self::In<'a>,
            ) -> R::Raw<'a> {
                if struct_return::<R::Raw<'a>>() {
                    let mut result = std::mem::MaybeUninit::<R::Raw<'a>>::uninit();
                    let send: extern "C-unwind" fn(
                        *mut R::Raw<'a>,
                        Recv,
                        Sel
                        $(, $arg::Raw<'a>)*
                    ) =
                        // SAFETY: `objc_msgSend_stret` takes the result
                        // pointer, the receiver, the selector, and the
                        // arguments with the ABI types of the descriptor,
                        // which the runtime check compares with the SDK.
                        unsafe { std::mem::transmute(runtime::msg_send(Recv::SUPER, true)) };
                    send(result.as_mut_ptr(), receiver, selector $(, $arg::raw(_args.$index))*);
                    // SAFETY: the dispatcher wrote the whole struct.
                    return unsafe { result.assume_init() };
                }
                let send: extern "C-unwind" fn(Recv, Sel $(, $arg::Raw<'a>)*) -> R::Raw<'a> =
                    // SAFETY: `objc_msgSend` takes the receiver, the
                    // selector, and the arguments with the ABI types of the
                    // descriptor, which the runtime check compares with the
                    // SDK.
                    unsafe { std::mem::transmute(runtime::msg_send(Recv::SUPER, false)) };
                send(receiver, selector $(, $arg::raw(_args.$index))*)
            }
        }
    };
}

args_tuple!();
args_tuple!(A0 0);
args_tuple!(A0 0, A1 1);
args_tuple!(A0 0, A1 1, A2 2);
args_tuple!(A0 0, A1 1, A2 2, A3 3);
args_tuple!(A0 0, A1 1, A2 2, A3 3, A4 4);
args_tuple!(A0 0, A1 1, A2 2, A3 3, A4 4, A5 5);
args_tuple!(A0 0, A1 1, A2 2, A3 3, A4 4, A5 5, A6 6);
args_tuple!(A0 0, A1 1, A2 2, A3 3, A4 4, A5 5, A6 6, A7 7);
args_tuple!(A0 0, A1 1, A2 2, A3 3, A4 4, A5 5, A6 6, A7 7, A8 8);
args_tuple!(A0 0, A1 1, A2 2, A3 3, A4 4, A5 5, A6 6, A7 7, A8 8, A9 9);

macro_rules! messages {
    ($(
        $vis:vis $name:ident : $kind:ident $receiver:ty, $selector:literal,
        ($($arg:ty),* $(,)?) -> $ret:ty;
    )*) => {
        $(
            $vis const $name: $crate::ffi::msg::Msg<$receiver, ($($arg,)*), $ret> =
                $crate::ffi::msg::Msg::$kind($selector);
        )*

        #[cfg(test)]
        pub(crate) const MESSAGES: &[$crate::ffi::checks::MsgInfo] = &[$($name.info(),)*];
    };
}
pub(crate) use messages;

#[cfg(test)]
impl<C, A, R> Msg<C, A, R>
where
    C: Receiver,
    A: Args + super::header::HeaderArgs,
    R: Encode + MsgOwnership + super::header::Header,
{
    pub(crate) const fn info(&self) -> super::checks::MsgInfo {
        super::checks::MsgInfo {
            receiver: C::NAME,
            receiver_kind: C::KIND,
            implementation: C::IMPLEMENTATION,
            kind: self.kind,
            selector: self.selector,
            ownership: R::OWNERSHIP,
            encoding: Self::encoding,
            signature: super::header::signature::<A, R>,
        }
    }

    fn encoding() -> String {
        let mut out = String::new();
        R::encode(&mut out);
        out.push_str("@:");
        A::encode(&mut out);
        out
    }
}

#[cfg(test)]
pub(crate) trait MsgOwnership {
    #[cfg(test)]
    const OWNERSHIP: Ownership;
}

#[cfg(test)]
impl<R: Ret> MsgOwnership for R {
    #[cfg(test)]
    const OWNERSHIP: Ownership = <R as Ret>::OWNERSHIP;
}

#[cfg(test)]
impl<X> MsgOwnership for Init<X> {
    #[cfg(test)]
    const OWNERSHIP: Ownership = Ownership::Owned;
}
