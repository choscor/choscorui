use super::callback::report_panic;
use super::class::Obj;
use super::encode::{Bool, Encode};
use super::foundation::{NSArray, NSObject, array_items};
use super::sdk::c_functions;
use std::ffi::{CStr, c_char, c_void};
use std::marker::{PhantomData, PhantomPinned};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::NonNull;

#[repr(C)]
struct BlockHeader {
    isa: *const c_void,
    flags: i32,
    reserved: i32,
    invoke: *const (),
}

#[repr(C)]
pub(crate) struct Block<A> {
    _opaque: [u8; 0],
    _args: PhantomData<fn(A)>,
    _marker: PhantomData<(*mut u8, PhantomPinned)>,
}

impl<A> Block<A> {
    fn invoke(&self) -> *const () {
        let header = NonNull::from(self).cast::<BlockHeader>();
        // SAFETY: every block starts with the Block ABI header, and the
        // block lives while it is borrowed.
        unsafe { header.as_ref() }.invoke
    }
}

impl Block<()> {
    pub(crate) fn call(&self) {
        let invoke: extern "C-unwind" fn(&Self) =
            // SAFETY: the `invoke` of a block without arguments takes the
            // block only.
            unsafe { std::mem::transmute(self.invoke()) };
        invoke(self);
    }
}

impl Block<(usize,)> {
    pub(crate) fn call(&self, value: usize) {
        let invoke: extern "C-unwind" fn(&Self, usize) =
            // SAFETY: the `invoke` of a block with one NSUInteger argument
            // takes the block and the value.
            unsafe { std::mem::transmute(self.invoke()) };
        invoke(self, value);
    }
}

impl<A> Encode for &Block<A> {
    fn encode(out: &mut String) {
        out.push_str("@?");
    }
}

impl<A> Encode for Option<&Block<A>> {
    fn encode(out: &mut String) {
        out.push_str("@?");
    }
}

#[repr(C)]
struct BlockDescriptor {
    reserved: usize,
    size: usize,
    signature: *const c_char,
}

const GLOBAL_FLAGS: i32 = (1 << 28) | (1 << 30);

c_functions! {
    statics {
        unsafe static _NSConcreteGlobalBlock: [*const c_void; 32];
    }
    functions {}
}

pub(crate) type AuthorizationArgs = (bool, Option<&'static Obj<NSObject>>);

pub(crate) type AuthorizationBlock = Block<AuthorizationArgs>;

pub(crate) trait AuthorizationHandler: 'static {
    fn finished(granted: bool);
}

extern "C" fn authorization_invoke<H: AuthorizationHandler>(
    _: &AuthorizationBlock,
    granted: Bool,
    _: Option<&Obj<NSObject>>,
) {
    if catch_unwind(|| H::finished(granted.get())).is_err() {
        report_panic("the authorization completion block");
    }
}

#[repr(C)]
pub(crate) struct GlobalBlock<A> {
    isa: *const c_void,
    flags: i32,
    reserved: i32,
    invoke: *const (),
    descriptor: &'static BlockDescriptor,
    _args: PhantomData<fn(A)>,
}

// SAFETY: a global block is immutable after creation and has no captures,
// so any thread can read it.
unsafe impl<A> Sync for GlobalBlock<A> {}
// SAFETY: as above, the block owns no thread-bound data.
unsafe impl<A> Send for GlobalBlock<A> {}

impl GlobalBlock<AuthorizationArgs> {
    pub(crate) fn authorization<H: AuthorizationHandler>() -> Self {
        static DESCRIPTOR: SyncDescriptor = SyncDescriptor(BlockDescriptor {
            reserved: 0,
            size: std::mem::size_of::<GlobalBlock<()>>(),
            signature: AUTHORIZATION_SIGNATURE.as_ptr(),
        });
        Self {
            isa: (&raw const _NSConcreteGlobalBlock).cast(),
            flags: GLOBAL_FLAGS,
            reserved: 0,
            invoke: authorization_invoke::<H> as *const (),
            descriptor: &DESCRIPTOR.0,
            _args: PhantomData,
        }
    }
}

const AUTHORIZATION_SIGNATURE: &CStr = if cfg!(target_arch = "aarch64") {
    c"v@?B@"
} else {
    c"v@?c@"
};

pub(crate) trait ObjectHandler<C>: 'static {
    const BOUNDARY: &'static str;
    fn call(object: Option<&Obj<C>>);
}

extern "C" fn object_invoke<C: 'static, H: ObjectHandler<C>>(
    _: &Block<(Option<&'static Obj<C>>,)>,
    object: Option<&Obj<C>>,
) {
    if catch_unwind(AssertUnwindSafe(|| H::call(object))).is_err() {
        report_panic(H::BOUNDARY);
    }
}

impl<C: 'static> GlobalBlock<(Option<&'static Obj<C>>,)> {
    pub(crate) fn object<H: ObjectHandler<C>>() -> Self {
        static DESCRIPTOR: SyncDescriptor = SyncDescriptor(BlockDescriptor {
            reserved: 0,
            size: std::mem::size_of::<GlobalBlock<()>>(),
            signature: c"v@?@".as_ptr(),
        });
        Self {
            isa: (&raw const _NSConcreteGlobalBlock).cast(),
            flags: GLOBAL_FLAGS,
            reserved: 0,
            invoke: object_invoke::<C, H> as *const (),
            descriptor: &DESCRIPTOR.0,
            _args: PhantomData,
        }
    }
}

pub(crate) type SpellingArgs = (
    isize,
    Option<&'static Obj<NSObject>>,
    Option<&'static Obj<NSObject>>,
    isize,
);

pub(crate) trait SpellingHandler: 'static {
    fn checked(mistakes: usize);
}

extern "C" fn spelling_invoke<H: SpellingHandler>(
    _: &Block<SpellingArgs>,
    _: isize,
    results: Option<&Obj<NSObject>>,
    _: Option<&Obj<NSObject>>,
    _: isize,
) {
    let checked = catch_unwind(AssertUnwindSafe(|| {
        let results = results.and_then(Obj::downcast::<NSArray>);
        H::checked(results.map_or(0, |results| array_items(results).count()));
    }));
    if checked.is_err() {
        report_panic("the spelling completion block");
    }
}

impl GlobalBlock<SpellingArgs> {
    pub(crate) fn spelling<H: SpellingHandler>() -> Self {
        static DESCRIPTOR: SyncDescriptor = SyncDescriptor(BlockDescriptor {
            reserved: 0,
            size: std::mem::size_of::<GlobalBlock<()>>(),
            signature: c"v@?q@@q".as_ptr(),
        });
        Self {
            isa: (&raw const _NSConcreteGlobalBlock).cast(),
            flags: GLOBAL_FLAGS,
            reserved: 0,
            invoke: spelling_invoke::<H> as *const (),
            descriptor: &DESCRIPTOR.0,
            _args: PhantomData,
        }
    }
}

impl<A> GlobalBlock<A> {
    pub(crate) fn as_block(&self) -> &Block<A> {
        let block = NonNull::from(self).cast::<Block<A>>();
        // SAFETY: a global block is a block; `Block` is a zero-sized handle
        // to the same address.
        unsafe { block.as_ref() }
    }
}

struct SyncDescriptor(BlockDescriptor);

// SAFETY: the descriptor is immutable and points at a static C string.
unsafe impl Sync for SyncDescriptor {}
