use super::ctypes::{CChar, CInt, CLong, CUint, CUlong, c_void};
use super::macros::{c_consts, callback, ffi_struct, ffi_union, libraries, opaque_types};
use super::xlib_xcb::{SharedDisplay, XlibEvent};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

opaque_types! {
    pub(crate) XDisplay = "Display";
    pub(crate) XimRec = "struct _XIM";
    pub(crate) XicRec = "struct _XIC";
    pub(crate) XrmHashBucketRec = "struct _XrmHashBucketRec";
    pub(crate) XWireEvent = "xEvent";
    pub(crate) XWireError = "xError";
    pub(crate) XErrorEventRec = "XErrorEvent";
}

pub(crate) type XimProc = Option<unsafe extern "C" fn(*mut XicRec, *mut CChar, *mut CChar)>;

pub(crate) type XimDestroyProc = Option<unsafe extern "C" fn(*mut XimRec, *mut CChar, *mut CChar)>;

pub(crate) type XicProc = Option<unsafe extern "C" fn(*mut XicRec, *mut CChar, *mut CChar) -> CInt>;

pub(crate) type XidProc = Option<unsafe extern "C" fn(*mut XDisplay, *mut CChar, *mut CChar)>;

pub(crate) type WireToEventProc =
    Option<unsafe extern "C" fn(*mut XDisplay, *mut XEvent, *mut XWireEvent) -> CInt>;

pub(crate) type WireToCookieProc =
    Option<unsafe extern "C" fn(*mut XDisplay, *mut XGenericEventCookie, *mut XWireEvent) -> CInt>;

pub(crate) type WireToErrorProc =
    Option<unsafe extern "C" fn(*mut XDisplay, *mut XErrorEventRec, *mut XWireError) -> CInt>;

pub(crate) type IoErrorHandler = Option<unsafe extern "C" fn(*mut XDisplay) -> CInt>;

pub(crate) type IoErrorExitHandler = Option<unsafe extern "C" fn(*mut XDisplay, *mut c_void)>;

ffi_struct! {
    pub(crate) struct XAnyEvent = "XAnyEvent" {
        pub(crate) r#type: CInt,
        pub(crate) serial: CUlong,
        pub(crate) send_event: CInt,
        pub(crate) display: *mut XDisplay,
        pub(crate) window: CUlong,
    }

    pub(crate) struct XKeyEvent = "XKeyEvent" {
        pub(crate) r#type: CInt,
        pub(crate) serial: CUlong,
        pub(crate) send_event: CInt,
        pub(crate) display: *mut XDisplay,
        pub(crate) window: CUlong,
        pub(crate) root: CUlong,
        pub(crate) subwindow: CUlong,
        pub(crate) time: CUlong,
        pub(crate) x: CInt,
        pub(crate) y: CInt,
        pub(crate) x_root: CInt,
        pub(crate) y_root: CInt,
        pub(crate) state: u32,
        pub(crate) keycode: u32,
        pub(crate) same_screen: CInt,
    }

    pub(crate) struct XGenericEventCookie = "XGenericEventCookie" {
        pub(crate) r#type: CInt,
        pub(crate) serial: CUlong,
        pub(crate) send_event: CInt,
        pub(crate) display: *mut XDisplay,
        pub(crate) extension: CInt,
        pub(crate) evtype: CInt,
        pub(crate) cookie: CUint,
        pub(crate) data: *mut c_void,
    }

    pub(crate) struct XimCallback = "XIMCallback" {
        pub(crate) client_data: *mut CChar,
        pub(crate) callback: XimProc,
    }

    pub(crate) struct XimDestroyCallback = "XIMCallback" {
        pub(crate) client_data: *mut CChar,
        pub(crate) callback: XimDestroyProc,
    }

    pub(crate) struct XicCallback = "XICCallback" {
        pub(crate) client_data: *mut CChar,
        pub(crate) callback: XicProc,
    }

    pub(crate) struct XimText = "XIMText" {
        pub(crate) length: u16,
        pub(crate) feedback: *mut CUlong,
        pub(crate) encoding_is_wchar: CInt,
        pub(crate) string: *mut CChar,
    }

    pub(crate) struct XimPreeditDraw = "XIMPreeditDrawCallbackStruct" {
        pub(crate) caret: CInt,
        pub(crate) chg_first: CInt,
        pub(crate) chg_length: CInt,
        pub(crate) text: *mut XimText,
    }

    pub(crate) struct XimStyles = "XIMStyles" {
        pub(crate) count_styles: u16,
        pub(crate) supported_styles: *mut CUlong,
    }

    pub(crate) struct XPoint = "XPoint" {
        pub(crate) x: i16,
        pub(crate) y: i16,
    }
}

ffi_union! {
    pub(crate) union XEvent = "XEvent" {
        pub(crate) r#type: CInt,
        pub(crate) xany: XAnyEvent,
        pub(crate) xkey: XKeyEvent,
        pub(crate) xcookie: XGenericEventCookie,
        pub(crate) pad: [CLong; 24],
    }
}

libraries! {
    pub(crate) struct Xlib {
        library: "libX11",
        sonames: ["libX11.so.6"],
        headers: ["X11/Xlib.h", "X11/Xutil.h", "X11/Xlibint.h"],
        pkg_config: "x11",
        package: "libx11-dev",
        functions {
            fn XInitThreads() -> CInt;
            fn XOpenDisplay(name: *const CChar) -> *mut XDisplay;
            fn XCloseDisplay(display: *mut XDisplay) -> CInt;
            fn XDefaultScreen(display: *mut XDisplay) -> CInt;
            fn XRootWindow(display: *mut XDisplay, screen: CInt) -> CUlong;
            fn XEventsQueued(display: *mut XDisplay, mode: CInt) -> CInt;
            fn XNextEvent(display: *mut XDisplay, event: *mut XEvent) -> CInt;
            fn XFlush(display: *mut XDisplay) -> CInt;
            fn XFilterEvent(event: *mut XEvent, window: CUlong) -> CInt;
            fn XFree(data: *mut c_void) -> CInt;
            fn XESetWireToEvent(
                display: *mut XDisplay,
                event_number: CInt,
                handler: WireToEventProc,
            ) -> WireToEventProc;
            fn XESetWireToEventCookie(
                display: *mut XDisplay,
                extension: CInt,
                handler: WireToCookieProc,
            ) -> WireToCookieProc;
            fn XESetWireToError(
                display: *mut XDisplay,
                error_number: CInt,
                handler: WireToErrorProc,
            ) -> WireToErrorProc;
            fn XSetIOErrorHandler(handler: IoErrorHandler) -> IoErrorHandler;
            fn XSetIOErrorExitHandler(
                display: *mut XDisplay,
                handler: IoErrorExitHandler,
                user_data: *mut c_void,
            );
            fn XSupportsLocale() -> CInt;
            fn XSetLocaleModifiers(modifiers: *const CChar) -> *mut CChar;
            fn XOpenIM(
                display: *mut XDisplay,
                database: *mut XrmHashBucketRec,
                name: *mut CChar,
                class: *mut CChar,
            ) -> *mut XimRec;
            fn XCloseIM(im: *mut XimRec) -> CInt;
            fn XRegisterIMInstantiateCallback(
                display: *mut XDisplay,
                database: *mut XrmHashBucketRec,
                name: *mut CChar,
                class: *mut CChar,
                callback: XidProc,
                client_data: *mut CChar,
            ) -> CInt;
            fn XUnregisterIMInstantiateCallback(
                display: *mut XDisplay,
                database: *mut XrmHashBucketRec,
                name: *mut CChar,
                class: *mut CChar,
                callback: XidProc,
                client_data: *mut CChar,
            ) -> CInt;
            fn XDestroyIC(ic: *mut XicRec);
            fn XSetICFocus(ic: *mut XicRec);
            fn XUnsetICFocus(ic: *mut XicRec);
            fn Xutf8LookupString(
                ic: *mut XicRec,
                event: *mut XKeyEvent,
                buffer: *mut CChar,
                bytes: CInt,
                keysym: *mut CUlong,
                status: *mut CInt,
            ) -> CInt;
        }
        variadic {
            fn XGetIMValues(im: *mut XimRec) -> *mut CChar;
            fn XSetIMValues(im: *mut XimRec) -> *mut CChar;
            fn XCreateIC(im: *mut XimRec) -> *mut XicRec;
            fn XSetICValues(ic: *mut XicRec) -> *mut CChar;
            fn XVaCreateNestedList(unused: CInt) -> *mut c_void;
        }
    }
}

c_consts! {
    pub(crate) fn constants;
    pub(crate) const KEY_PRESS: CInt = 2 => "KeyPress";
    pub(crate) const KEY_RELEASE: CInt = 3 => "KeyRelease";
    const PROPERTY_NOTIFY: CInt = 28 => "PropertyNotify";
    pub(crate) const GENERIC_EVENT: CInt = 35 => "GenericEvent";
    pub(crate) const QUEUED_AFTER_READING: CInt = 1 => "QueuedAfterReading";
    const XIM_PREEDIT_CALLBACKS: CUlong = 0x0002 => "XIMPreeditCallbacks";
    const XIM_STATUS_NOTHING: CUlong = 0x0400 => "XIMStatusNothing";
    const XIM_STATUS_NONE: CUlong = 0x0800 => "XIMStatusNone";
    const X_LOOKUP_CHARS: CInt = 2 => "XLookupChars";
    const X_LOOKUP_BOTH: CInt = 4 => "XLookupBoth";
    const X_BUFFER_OVERFLOW: CInt = -1 => "XBufferOverflow";
}

const XN_QUERY_INPUT_STYLE: &std::ffi::CStr = c"queryInputStyle";
const XN_DESTROY_CALLBACK: &std::ffi::CStr = c"destroyCallback";
const XN_INPUT_STYLE: &std::ffi::CStr = c"inputStyle";
const XN_CLIENT_WINDOW: &std::ffi::CStr = c"clientWindow";
const XN_FOCUS_WINDOW: &std::ffi::CStr = c"focusWindow";
const XN_PREEDIT_ATTRIBUTES: &std::ffi::CStr = c"preeditAttributes";
const XN_PREEDIT_START_CALLBACK: &std::ffi::CStr = c"preeditStartCallback";
const XN_PREEDIT_DONE_CALLBACK: &std::ffi::CStr = c"preeditDoneCallback";
const XN_PREEDIT_DRAW_CALLBACK: &std::ffi::CStr = c"preeditDrawCallback";
const XN_PREEDIT_CARET_CALLBACK: &std::ffi::CStr = c"preeditCaretCallback";
const XN_SPOT_LOCATION: &std::ffi::CStr = c"spotLocation";

fn name(name: &std::ffi::CStr) -> *const CChar {
    name.as_ptr().cast()
}

fn end() -> *const CChar {
    std::ptr::null()
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum PreeditChange {
    Start(u32),
    Draw {
        window: u32,
        caret: usize,
        first: usize,
        length: usize,
        text: String,
    },
    Done(u32),
}

thread_local! {
    static CHANGES: RefCell<Vec<PreeditChange>> = const { RefCell::new(Vec::new()) };
}

fn queue(change: PreeditChange) {
    CHANGES.with(|changes| changes.borrow_mut().push(change));
}

fn window_of(client_data: *mut CChar) -> u32 {
    u32::try_from(client_data.addr()).unwrap_or(0)
}

/// # Safety
///
/// `text` is null or points at a valid `XIMText`.
unsafe fn text_of(text: *const XimText) -> String {
    if text.is_null() {
        return String::new();
    }
    // SAFETY: the caller passes a valid `XIMText`.
    let text = unsafe { *text };
    if text.string.is_null() {
        return String::new();
    }
    if text.encoding_is_wchar == 0 {
        // SAFETY: a multi-byte string is NUL-terminated.
        let bytes = unsafe { std::ffi::CStr::from_ptr(text.string.cast()) };
        return bytes.to_string_lossy().into_owned();
    }
    let wide = text.string.cast::<i32>();
    // SAFETY: a wide string holds `length` characters.
    let units = unsafe { std::slice::from_raw_parts(wide, usize::from(text.length)) };
    units
        .iter()
        .filter_map(|unit| u32::try_from(*unit).ok().and_then(char::from_u32))
        .collect()
}

callback! {
    /// # Safety
    ///
    /// Xlib passes the client data of the callback, which holds the window.
    fn preedit_start(_ic: *mut XicRec, client_data: *mut CChar, _data: *mut CChar) -> CInt
        [boundary "XIM preedit start", fallback -1]
    {
        queue(PreeditChange::Start(window_of(client_data)));
        -1
    }

    /// # Safety
    ///
    /// Xlib passes the client data of the callback and a valid
    /// `XIMPreeditDrawCallbackStruct`.
    fn preedit_draw(_ic: *mut XicRec, client_data: *mut CChar, data: *mut CChar)
        [boundary "XIM preedit draw", fallback ()]
    {
        if data.is_null() {
            return;
        }
        // SAFETY: Xlib passes a valid draw structure.
        let draw = unsafe { *data.cast::<XimPreeditDraw>() };
        // SAFETY: the text is null or valid.
        let text = unsafe { text_of(draw.text) };
        let count = |value: CInt| usize::try_from(value).unwrap_or(0);
        queue(PreeditChange::Draw {
            window: window_of(client_data),
            caret: count(draw.caret),
            first: count(draw.chg_first),
            length: count(draw.chg_length),
            text,
        });
    }

    /// # Safety
    ///
    /// Xlib passes the client data of the callback.
    fn preedit_done(_ic: *mut XicRec, client_data: *mut CChar, _data: *mut CChar)
        [boundary "XIM preedit done", fallback ()]
    {
        queue(PreeditChange::Done(window_of(client_data)));
    }

    /// # Safety
    ///
    /// Xlib passes valid arguments; the callback reads none of them.
    fn preedit_caret(_ic: *mut XicRec, _client_data: *mut CChar, _data: *mut CChar)
        [boundary "XIM preedit caret", fallback ()]
    {
    }

    /// # Safety
    ///
    /// The client data is the `AtomicBool` of an `XimWatch`, which lives
    /// until its registration ends.
    fn instantiated(_display: *mut XDisplay, client_data: *mut CChar, _data: *mut CChar)
        [boundary "XIM instantiate", fallback ()]
    {
        if client_data.is_null() {
            return;
        }
        // SAFETY: the client data points at a live `AtomicBool`, which any
        // thread can set.
        let flag = unsafe { &*client_data.cast_const().cast::<AtomicBool>() };
        flag.store(true, Ordering::Release);
    }

    /// # Safety
    ///
    /// The client data is the `alive` cell of an `InputMethod`, which
    /// lives until after the method closes. Xlib calls the callback while
    /// it handles the connection of the method, which only the thread of
    /// the method uses.
    fn destroyed(_im: *mut XimRec, client_data: *mut CChar, _data: *mut CChar)
        [boundary "XIM destroy", fallback ()]
    {
        if client_data.is_null() {
            return;
        }
        // SAFETY: the client data points at a live cell of this thread.
        let alive = unsafe { &*client_data.cast_const().cast::<Cell<bool>>() };
        alive.set(false);
    }
}

pub(crate) struct XlibDisplay {
    lib: &'static Xlib,
    raw: *mut XDisplay,
}

impl XlibDisplay {
    pub(crate) fn open() -> Option<Self> {
        let lib = library().ok()?;
        // SAFETY: null opens the display of `DISPLAY`.
        let raw = unsafe { (lib.XOpenDisplay)(std::ptr::null()) };
        (!raw.is_null()).then_some(Self { lib, raw })
    }

    pub(in crate::ffi) fn raw(&self) -> *mut XDisplay {
        self.raw
    }

    pub(in crate::ffi) fn default_screen(&self) -> CInt {
        // SAFETY: the display is open.
        unsafe { (self.lib.XDefaultScreen)(self.raw) }
    }
}

impl Drop for XlibDisplay {
    fn drop(&mut self) {
        // SAFETY: this is the only close of the display.
        unsafe { (self.lib.XCloseDisplay)(self.raw) };
    }
}

pub(crate) fn take_preedit_changes() -> Vec<PreeditChange> {
    CHANGES.with(|changes| std::mem::take(&mut *changes.borrow_mut()))
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ImEvent {
    Key {
        window: u32,
        keycode: u8,
        pressed: bool,
    },
    Commit {
        window: u32,
        text: String,
    },
    Preedit(PreeditChange),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum XlibError {
    Library(super::dl::LoadError),
    Threads,
}

pub(in crate::ffi) fn library() -> Result<&'static Xlib, XlibError> {
    static READY: OnceLock<bool> = OnceLock::new();
    let lib = Xlib::get().map_err(XlibError::Library)?;
    // SAFETY: the first call of the process, before any other Xlib call
    // of this crate.
    let ready = *READY.get_or_init(|| unsafe { (lib.XInitThreads)() } != 0);
    if ready {
        Ok(lib)
    } else {
        Err(XlibError::Threads)
    }
}

fn with_xim_locale<T>(lib: &Xlib, f: impl FnOnce() -> T) -> Option<T> {
    super::libc::with_utf8_ctype(|| {
        // SAFETY: the call reads the current locale.
        if unsafe { (lib.XSupportsLocale)() } == 0 {
            return None;
        }
        // SAFETY: the empty string reads `XMODIFIERS`.
        unsafe { (lib.XSetLocaleModifiers)(name(c"")) };
        Some(f())
    })
    .flatten()
}

fn is_property_notify(kind: CInt) -> bool {
    kind == PROPERTY_NOTIFY
}

pub(crate) struct XimWatch {
    display: Rc<SharedDisplay>,
    instantiable: Box<AtomicBool>,
    watching: Cell<bool>,
}

impl XimWatch {
    pub(crate) fn new(display: &Rc<SharedDisplay>) -> Self {
        Self {
            display: Rc::clone(display),
            instantiable: Box::new(AtomicBool::new(false)),
            watching: Cell::new(false),
        }
    }

    fn flag(&self) -> *mut CChar {
        (&raw const *self.instantiable).cast_mut().cast()
    }

    pub(crate) fn watch(&self) -> bool {
        if self.watching.get() {
            return true;
        }
        if self.display.lost() {
            return false;
        }
        let lib = self.display.lib();
        let registered = with_xim_locale(lib, || {
            // SAFETY: the display is open; null takes the defaults. The
            // flag lives until `unwatch` or the drop of `self`.
            unsafe {
                (lib.XRegisterIMInstantiateCallback)(
                    self.display.raw(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    Some(instantiated),
                    self.flag(),
                )
            }
        });
        self.watching
            .set(registered.is_some_and(|registered| registered != 0));
        self.display.flush();
        self.watching.get()
    }

    pub(crate) fn unwatch(&self) {
        if !self.watching.replace(false) {
            return;
        }
        let lib = self.display.lib();
        with_xim_locale(lib, || {
            // SAFETY: the arguments match those of the registration.
            unsafe {
                (lib.XUnregisterIMInstantiateCallback)(
                    self.display.raw(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    Some(instantiated),
                    self.flag(),
                )
            }
        });
        self.display.flush();
    }

    pub(crate) fn take_instantiable(&self) -> bool {
        self.instantiable.swap(false, Ordering::Acquire)
    }
}

impl Drop for XimWatch {
    fn drop(&mut self) {
        self.unwatch();
    }
}

impl SharedDisplay {
    pub(crate) fn filter(&self, event: &mut XlibEvent) -> bool {
        if self.lost() {
            return false;
        }
        let lib = self.lib();
        let watched = is_property_notify(event.kind()) && event.window() == self.root0();
        let raw = event.raw();
        let filter = || {
            // SAFETY: the event is a whole event of this display.
            unsafe { (lib.XFilterEvent)(raw, 0) != 0 }
        };
        if watched {
            return with_xim_locale(lib, filter).unwrap_or(false);
        }
        filter()
    }

    pub(crate) fn put_back(
        &self,
        event: &XlibEvent,
        contexts: &dyn Fn(u32) -> Option<*mut XicRec>,
    ) -> Option<ImEvent> {
        let kind = event.kind();
        let mut key = event.key()?;
        let window = u32::try_from(key.window).unwrap_or(0);
        if key.keycode != 0 {
            return Some(ImEvent::Key {
                window,
                keycode: u8::try_from(key.keycode).unwrap_or(0),
                pressed: kind == KEY_PRESS,
            });
        }
        if kind != KEY_PRESS {
            return None;
        }
        let ic = contexts(window)?;
        let text = self.lookup(ic, &mut key)?;
        Some(ImEvent::Commit { window, text })
    }

    fn lookup(&self, ic: *mut XicRec, key: &mut XKeyEvent) -> Option<String> {
        let lib = self.lib();
        let mut buffer = vec![CChar(0); 256];
        loop {
            let mut status: CInt = 0;
            let length = CInt::try_from(buffer.len()).unwrap_or(CInt::MAX);
            // SAFETY: the buffer holds `length` bytes; the key event came
            // from the input method of `ic`, which is alive.
            let count = unsafe {
                (lib.Xutf8LookupString)(
                    ic,
                    key,
                    buffer.as_mut_ptr(),
                    length,
                    std::ptr::null_mut(),
                    &raw mut status,
                )
            };
            let count = usize::try_from(count).unwrap_or(0);
            if status == X_BUFFER_OVERFLOW {
                buffer.resize(count + 1, CChar(0));
                continue;
            }
            if status != X_LOOKUP_CHARS && status != X_LOOKUP_BOTH {
                return None;
            }
            let bytes: Vec<u8> = buffer[..count]
                .iter()
                .map(|c| u8::from_ne_bytes(c.0.to_ne_bytes()))
                .collect();
            return String::from_utf8(bytes).ok();
        }
    }
}

pub(crate) enum Opened {
    Method(Rc<InputMethod>),
    Unusable,
    Missing,
}

struct DestroyWatch {
    alive: Cell<bool>,
    callback: XimDestroyCallback,
}

pub(crate) struct InputMethod {
    display: Rc<SharedDisplay>,
    im: *mut XimRec,
    style: CUlong,
    watch: Option<Box<DestroyWatch>>,
}

impl InputMethod {
    pub(crate) fn open(display: &Rc<SharedDisplay>) -> Opened {
        if display.lost() {
            return Opened::Missing;
        }
        let lib = display.lib();
        let im = with_xim_locale(lib, || {
            // SAFETY: the display is open; null takes the defaults.
            unsafe {
                (lib.XOpenIM)(
                    display.raw(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            }
        })
        .unwrap_or(std::ptr::null_mut());
        if im.is_null() {
            return Opened::Missing;
        }
        let mut watch = Box::new(DestroyWatch {
            alive: Cell::new(true),
            callback: XimDestroyCallback {
                client_data: std::ptr::null_mut(),
                callback: Some(destroyed),
            },
        });
        watch.callback.client_data = (&raw const watch.alive).cast_mut().cast();
        let mut method = Self {
            display: Rc::clone(display),
            im,
            style: 0,
            watch: Some(watch),
        };
        let Some(style) = method.callback_style() else {
            return Opened::Unusable;
        };
        method.style = style;
        let Some(callback) = method.watch.as_ref().map(|watch| &raw const watch.callback) else {
            return Opened::Unusable;
        };
        // SAFETY: the list names one value and ends with null. The
        // callback structure and its cell live in the box until after the
        // method closes.
        let failed =
            unsafe { (lib.XSetIMValues)(method.im, name(XN_DESTROY_CALLBACK), callback, end()) };
        if !failed.is_null() {
            return Opened::Unusable;
        }
        display.flush();
        Opened::Method(Rc::new(method))
    }

    fn callback_style(&self) -> Option<CUlong> {
        let lib = self.display.lib();
        let mut styles: *mut XimStyles = std::ptr::null_mut();
        // SAFETY: the list names one value and ends with null; the result
        // goes to `styles`.
        let failed = unsafe {
            (lib.XGetIMValues)(self.im, name(XN_QUERY_INPUT_STYLE), &raw mut styles, end())
        };
        if !failed.is_null() || styles.is_null() {
            return None;
        }
        // SAFETY: Xlib returned a valid list.
        let list = unsafe { *styles };
        // SAFETY: the list holds `count_styles` styles.
        let supported = unsafe {
            std::slice::from_raw_parts(list.supported_styles, usize::from(list.count_styles))
        };
        let wanted = [
            XIM_PREEDIT_CALLBACKS | XIM_STATUS_NOTHING,
            XIM_PREEDIT_CALLBACKS | XIM_STATUS_NONE,
        ];
        let found = supported
            .iter()
            .copied()
            .find(|style| wanted.contains(style));
        // SAFETY: Xlib allocated the list for the caller.
        unsafe { (lib.XFree)(styles.cast()) };
        found
    }

    pub(crate) fn is_alive(&self) -> bool {
        self.watch.as_ref().is_some_and(|watch| watch.alive.get()) && !self.display.lost()
    }

    pub(crate) fn create_context(self: &Rc<Self>, window: u32) -> Option<InputContext> {
        if !self.is_alive() {
            return None;
        }
        let lib = self.display.lib();
        let data = std::ptr::without_provenance_mut::<CChar>(window as usize);
        let callbacks = Box::new(Callbacks {
            start: XicCallback {
                client_data: data,
                callback: Some(preedit_start),
            },
            draw: XimCallback {
                client_data: data,
                callback: Some(preedit_draw),
            },
            done: XimCallback {
                client_data: data,
                callback: Some(preedit_done),
            },
            caret: XimCallback {
                client_data: data,
                callback: Some(preedit_caret),
            },
        });
        // SAFETY: the list pairs names with pointers to callbacks that
        // live in the box, and ends with null.
        let attributes = unsafe {
            (lib.XVaCreateNestedList)(
                0,
                name(XN_PREEDIT_START_CALLBACK),
                &raw const callbacks.start,
                name(XN_PREEDIT_DONE_CALLBACK),
                &raw const callbacks.done,
                name(XN_PREEDIT_DRAW_CALLBACK),
                &raw const callbacks.draw,
                name(XN_PREEDIT_CARET_CALLBACK),
                &raw const callbacks.caret,
                end(),
            )
        };
        if attributes.is_null() {
            return None;
        }
        let xid = CUlong::from(window);
        // SAFETY: the list pairs names with values of their types, and
        // ends with null.
        let ic = unsafe {
            (lib.XCreateIC)(
                self.im,
                name(XN_INPUT_STYLE),
                self.style,
                name(XN_CLIENT_WINDOW),
                xid,
                name(XN_FOCUS_WINDOW),
                xid,
                name(XN_PREEDIT_ATTRIBUTES),
                attributes,
                end(),
            )
        };
        // SAFETY: the nested list came from `XVaCreateNestedList`.
        unsafe { (lib.XFree)(attributes) };
        self.display.flush();
        (!ic.is_null()).then(|| InputContext {
            method: Rc::clone(self),
            ic,
            _callbacks: callbacks,
        })
    }
}

impl Drop for InputMethod {
    fn drop(&mut self) {
        if self.is_alive() {
            // SAFETY: the input method is open, and every context closed
            // before, because each holds the method.
            unsafe { (self.display.lib().XCloseIM)(self.im) };
            self.display.flush();
        } else if self.display.lost()
            && let Some(watch) = self.watch.take()
        {
            Box::leak(watch);
        }
    }
}

struct Callbacks {
    start: XicCallback,
    draw: XimCallback,
    done: XimCallback,
    caret: XimCallback,
}

pub(crate) struct InputContext {
    method: Rc<InputMethod>,
    ic: *mut XicRec,
    _callbacks: Box<Callbacks>,
}

impl InputContext {
    pub(crate) fn raw(&self) -> Option<*mut XicRec> {
        self.method.is_alive().then_some(self.ic)
    }

    pub(crate) fn set_focus(&self, focused: bool) {
        let Some(ic) = self.raw() else {
            return;
        };
        let lib = self.method.display.lib();
        if focused {
            // SAFETY: the context is open.
            unsafe { (lib.XSetICFocus)(ic) };
        } else {
            // SAFETY: the context is open.
            unsafe { (lib.XUnsetICFocus)(ic) };
        }
        self.method.display.flush();
    }

    pub(crate) fn set_spot(&self, (x, y): (i16, i16)) {
        let Some(ic) = self.raw() else {
            return;
        };
        let lib = self.method.display.lib();
        let point = XPoint { x, y };
        // SAFETY: the list names one value and ends with null; Xlib copies
        // the point when the list is set.
        let attributes = unsafe {
            (lib.XVaCreateNestedList)(0, name(XN_SPOT_LOCATION), &raw const point, end())
        };
        if attributes.is_null() {
            return;
        }
        // SAFETY: the list names one value and ends with null.
        unsafe { (lib.XSetICValues)(ic, name(XN_PREEDIT_ATTRIBUTES), attributes, end()) };
        // SAFETY: the nested list came from `XVaCreateNestedList`.
        unsafe { (lib.XFree)(attributes) };
        self.method.display.flush();
    }
}

impl Drop for InputContext {
    fn drop(&mut self) {
        if let Some(ic) = self.raw() {
            // SAFETY: this is the only destruction of the context.
            unsafe { (self.method.display.lib().XDestroyIC)(ic) };
            self.method.display.flush();
        }
    }
}

#[cfg(test)]
pub(crate) fn layouts() -> Vec<super::checks::StructItem> {
    vec![
        XAnyEvent::layout(),
        XKeyEvent::layout(),
        XGenericEventCookie::layout(),
        XimCallback::layout(),
        XimDestroyCallback::layout(),
        XicCallback::layout(),
        XimText::layout(),
        XimPreeditDraw::layout(),
        XimStyles::layout(),
        XPoint::layout(),
        XEvent::layout(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::ImeEvent;
    use crate::native::x11::ime::Composition;

    fn draw(window: *mut CChar, caret: CInt, (first, length): (CInt, CInt), text: &std::ffi::CStr) {
        let mut ximtext = XimText {
            length: u16::try_from(text.to_str().unwrap().chars().count()).unwrap(),
            feedback: std::ptr::null_mut(),
            encoding_is_wchar: 0,
            string: text.as_ptr().cast_mut().cast(),
        };
        let mut draw = XimPreeditDraw {
            caret,
            chg_first: first,
            chg_length: length,
            text: &raw mut ximtext,
        };
        // SAFETY: the arguments are valid, as Xlib passes them.
        unsafe { preedit_draw(std::ptr::null_mut(), window, (&raw mut draw).cast()) };
    }

    #[test]
    fn callbacks_queue_the_preedit_changes_of_their_window() {
        let window = std::ptr::without_provenance_mut::<CChar>(0x2a);
        // SAFETY: the arguments are valid, as Xlib passes them.
        unsafe { preedit_start(std::ptr::null_mut(), window, std::ptr::null_mut()) };
        draw(window, 3, (0, 0), c"xin chào");
        // SAFETY: as above.
        unsafe { preedit_done(std::ptr::null_mut(), window, std::ptr::null_mut()) };
        assert_eq!(
            take_preedit_changes(),
            vec![
                PreeditChange::Start(0x2a),
                PreeditChange::Draw {
                    window: 0x2a,
                    caret: 3,
                    first: 0,
                    length: 0,
                    text: "xin chào".to_owned(),
                },
                PreeditChange::Done(0x2a),
            ]
        );
        assert!(take_preedit_changes().is_empty());
    }

    #[test]
    fn preedit_callbacks_and_a_commit_give_the_ime_events() {
        let window = std::ptr::without_provenance_mut::<CChar>(7);
        // SAFETY: the arguments are valid, as Xlib passes them.
        unsafe { preedit_start(std::ptr::null_mut(), window, std::ptr::null_mut()) };
        draw(window, 2, (0, 0), c"ni");
        draw(window, 2, (0, 2), c"你😀");
        let mut events: Vec<ImEvent> = take_preedit_changes()
            .into_iter()
            .map(ImEvent::Preedit)
            .collect();
        events.push(ImEvent::Commit {
            window: 7,
            text: "你😀".to_owned(),
        });
        draw(window, 0, (0, 2), c"");
        // SAFETY: as above.
        unsafe { preedit_done(std::ptr::null_mut(), window, std::ptr::null_mut()) };
        events.extend(take_preedit_changes().into_iter().map(ImEvent::Preedit));
        // SAFETY: as above.
        unsafe { preedit_start(std::ptr::null_mut(), window, std::ptr::null_mut()) };
        draw(window, 1, (0, 0), c"a");
        // SAFETY: as above.
        unsafe { preedit_done(std::ptr::null_mut(), window, std::ptr::null_mut()) };
        events.extend(take_preedit_changes().into_iter().map(ImEvent::Preedit));

        let mut composition = Composition::default();
        let converted: Vec<(u32, ImeEvent)> = events
            .into_iter()
            .filter_map(|event| composition.convert(event))
            .collect();
        let ime = |event| (7, event);
        assert_eq!(
            converted,
            vec![
                ime(ImeEvent::SetMarkedText {
                    text: "ni".into(),
                    selected_utf16: 2..2,
                    replacement_utf16: None,
                }),
                ime(ImeEvent::SetMarkedText {
                    text: "你😀".into(),
                    selected_utf16: 3..3,
                    replacement_utf16: None,
                }),
                ime(ImeEvent::CommitText {
                    text: "你😀".into(),
                    replacement_utf16: None,
                }),
                ime(ImeEvent::SetMarkedText {
                    text: "a".into(),
                    selected_utf16: 1..1,
                    replacement_utf16: None,
                }),
                ime(ImeEvent::Unmark),
            ]
        );
    }
}
