use std::ffi::{CStr, CString, c_char, c_void};

pub(crate) type Id = *mut c_void;
type Sel = *mut c_void;

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct NativePoint {
    pub(crate) x: f64,
    pub(crate) y: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct NativeRange {
    pub(crate) location: usize,
    pub(crate) length: usize,
}

#[allow(
    unsafe_code,
    reason = "the test declares the runtime functions that it calls"
)]
#[link(name = "objc")]
unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> Id;
    fn sel_registerName(name: *const c_char) -> Sel;
    fn objc_msgSend();
}

#[allow(
    unsafe_code,
    reason = "the test looks up AppKit classes in the runtime"
)]
pub(crate) fn class(name: &CStr) -> Id {
    // SAFETY: `name` is a NUL-terminated string that lives for the call.
    unsafe { objc_getClass(name.as_ptr()) }
}

#[allow(unsafe_code, reason = "the test registers the selectors that it sends")]
fn selector(name: &CStr) -> Sel {
    // SAFETY: `name` is a NUL-terminated string that lives for the call.
    unsafe { sel_registerName(name.as_ptr()) }
}

pub(crate) trait Args {
    fn send<R>(self, receiver: Id, selector: Sel) -> R;
}

macro_rules! args {
    ($($arg:ident $index:tt),*) => {
        impl<$($arg),*> Args for ($($arg,)*) {
            #[allow(unsafe_code, reason = "the test sends messages through objc_msgSend, cast to the argument types of each message")]
            fn send<R>(self, receiver: Id, selector: Sel) -> R {
                let send: extern "C" fn(Id, Sel $(, $arg)*) -> R =
                    // SAFETY: on arm64 and x86-64, `objc_msgSend` takes the
                    // receiver, the selector, and the arguments with their
                    // C ABI. Each call in the test uses the SDK argument and
                    // result types of its selector, and no result is a
                    // struct larger than 16 bytes.
                    unsafe { std::mem::transmute(objc_msgSend as *const ()) };
                send(receiver, selector $(, self.$index)*)
            }
        }
    };
}

args!();
args!(A0 0);
args!(A0 0, A1 1);
args!(A0 0, A1 1, A2 2);
args!(A0 0, A1 1, A2 2, A3 3, A4 4, A5 5, A6 6, A7 7, A8 8);
args!(A0 0, A1 1, A2 2, A3 3, A4 4, A5 5, A6 6, A7 7, A8 8, A9 9);

pub(crate) fn send<A: Args, R>(receiver: Id, name: &CStr, args: A) -> R {
    args.send(receiver, selector(name))
}

pub(crate) fn ns_string(text: &str) -> Id {
    let text = CString::new(text).unwrap();
    send(
        class(c"NSString"),
        c"stringWithUTF8String:",
        (text.as_ptr(),),
    )
}

#[allow(unsafe_code, reason = "the test reads the UTF-8 buffer of an NSString")]
pub(crate) fn rust_string(string: Id) -> String {
    let utf8: *const c_char = send(string, c"UTF8String", ());
    assert!(!utf8.is_null());
    // SAFETY: `UTF8String` returns a NUL-terminated buffer that lives as
    // long as the string, which the current autorelease pool keeps.
    unsafe { CStr::from_ptr(utf8) }.to_str().unwrap().to_owned()
}

pub(crate) fn first_window() -> Id {
    let application: Id = send(class(c"NSApplication"), c"sharedApplication", ());
    let windows: Id = send(application, c"windows", ());
    let window: Id = send(windows, c"objectAtIndex:", (0usize,));
    assert!(!window.is_null());
    window
}

pub(crate) fn content_view() -> Id {
    send(first_window(), c"contentView", ())
}

pub(crate) fn accessibility_child(index: usize) -> Id {
    let children: Id = send(content_view(), c"accessibilityChildren", ());
    send(children, c"objectAtIndex:", (index,))
}
