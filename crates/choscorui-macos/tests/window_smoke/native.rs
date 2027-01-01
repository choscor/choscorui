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
    reason = "the scroll test creates a Core Graphics event with deltas that the NSEvent factories cannot make"
)]
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventCreateScrollWheelEvent2(
        source: Id,
        units: u32,
        count: u32,
        y: i32,
        x: i32,
        z: i32,
    ) -> Id;
}

#[allow(
    unsafe_code,
    reason = "the scroll test releases the event that it creates"
)]
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(object: Id);
}

#[allow(
    unsafe_code,
    reason = "the test looks up AppKit classes in the runtime"
)]
pub(crate) fn class(name: &CStr) -> Id {
    unsafe { objc_getClass(name.as_ptr()) }
}

#[allow(unsafe_code, reason = "the test registers the selectors that it sends")]
fn selector(name: &CStr) -> Sel {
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

#[allow(
    unsafe_code,
    reason = "the test creates and releases a Core Graphics event"
)]
pub(crate) fn scroll_event(units: u32, y: i32) -> Id {
    let cg = unsafe { CGEventCreateScrollWheelEvent2(std::ptr::null_mut(), units, 1, y, 0, 0) };
    assert!(!cg.is_null());
    let event: Id = send(class(c"NSEvent"), c"eventWithCGEvent:", (cg,));
    unsafe { CFRelease(cg) };
    assert!(!event.is_null());
    event
}
