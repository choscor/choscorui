pub(crate) mod cursor;
pub(crate) mod protocols;
pub(crate) mod sys;

use super::ctypes::{CChar, CInt, c_void};
use crate::ffi::macros::callback;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::ffi::{CStr, CString};
use std::fmt;
use std::os::fd::{AsRawFd, BorrowedFd, FromRawFd, OwnedFd};
use std::rc::Rc;
use sys::{Interface, WaylandClient, WlArgument, WlDisplay, WlInterface, WlMessage, WlProxy};

pub(crate) use protocols::*;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(crate) struct ObjectId(pub(crate) u64);

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum WaylandError {
    Library(super::dl::LoadError),
    ConnectFailed,
    Connection(String),
    BadRequest {
        interface: &'static str,
        opcode: u16,
        reason: &'static str,
    },
    NoObject(&'static str),
}

impl fmt::Display for WaylandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Library(error) => write!(f, "{error}"),
            Self::ConnectFailed => f.write_str("no Wayland compositor accepted the connection"),
            Self::Connection(reason) => write!(f, "the Wayland connection failed: {reason}"),
            Self::BadRequest {
                interface,
                opcode,
                reason,
            } => write!(f, "request {opcode} of {interface}: {reason}"),
            Self::NoObject(interface) => write!(f, "libwayland did not create a {interface}"),
        }
    }
}

impl std::error::Error for WaylandError {}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Arg<'a> {
    Int(i32),
    Uint(u32),
    Str(Option<&'a str>),
    Object(Option<&'a Proxy>),
    NewId,
    Bind(&'static Interface, u32),
    Fd(BorrowedFd<'a>),
}

#[derive(Debug)]
pub(crate) enum Value {
    Int(i32),
    Uint(u32),
    Fixed(f64),
    Str(Option<String>),
    Object(Option<ObjectId>),
    NewId(Proxy),
    Array(Vec<u8>),
    Fd(OwnedFd),
}

impl Value {
    pub(crate) fn int(&self) -> i32 {
        match self {
            Self::Int(value) => *value,
            Self::Uint(value) => value.cast_signed(),
            _ => 0,
        }
    }

    pub(crate) fn uint(&self) -> u32 {
        match self {
            Self::Uint(value) => *value,
            Self::Int(value) => value.cast_unsigned(),
            _ => 0,
        }
    }

    pub(crate) fn fixed(&self) -> f64 {
        match self {
            Self::Fixed(value) => *value,
            _ => 0.0,
        }
    }

    pub(crate) fn object(&self) -> Option<ObjectId> {
        match self {
            Self::Object(id) => *id,
            _ => None,
        }
    }

    pub(crate) fn str_opt(&self) -> Option<&str> {
        match self {
            Self::Str(text) => text.as_deref(),
            _ => None,
        }
    }

    pub(crate) fn str(&self) -> &str {
        match self {
            Self::Str(Some(text)) => text,
            _ => "",
        }
    }

    pub(crate) fn array(&self) -> &[u8] {
        match self {
            Self::Array(bytes) => bytes,
            _ => &[],
        }
    }

    pub(crate) fn take_proxy(&mut self) -> Option<Proxy> {
        match std::mem::replace(self, Self::Int(0)) {
            Self::NewId(proxy) => Some(proxy),
            other => {
                *self = other;
                None
            }
        }
    }

    pub(crate) fn take_fd(&mut self) -> Option<OwnedFd> {
        match std::mem::replace(self, Self::Int(0)) {
            Self::Fd(fd) => Some(fd),
            other => {
                *self = other;
                None
            }
        }
    }
}

#[derive(Debug)]
pub(crate) struct Event {
    pub(crate) object: ObjectId,
    pub(crate) opcode: u16,
    pub(crate) args: Vec<Value>,
}

impl Event {
    pub(crate) fn arg(&self, index: usize) -> &Value {
        const ZERO: Value = Value::Int(0);
        self.args.get(index).unwrap_or(&ZERO)
    }

    pub(crate) fn arg_mut(&mut self, index: usize) -> Option<&mut Value> {
        self.args.get_mut(index)
    }
}

struct Display {
    lib: &'static WaylandClient,
    raw: *mut WlDisplay,
    events: RefCell<VecDeque<Event>>,
    next_id: Cell<u64>,
}

impl Drop for Display {
    fn drop(&mut self) {
        unsafe { (self.lib.wl_display_disconnect)(self.raw) }
    }
}

pub(crate) struct Connection {
    display: Rc<Display>,
}

pub(crate) struct ReadGuard<'a> {
    connection: &'a Connection,
    done: bool,
}

impl ReadGuard<'_> {
    pub(crate) fn read(mut self) -> Result<(), WaylandError> {
        self.done = true;
        let display = &self.connection.display;
        let result = unsafe { (display.lib.wl_display_read_events)(display.raw) };
        if result < 0 {
            return Err(self.connection.failure());
        }
        Ok(())
    }
}

impl Drop for ReadGuard<'_> {
    fn drop(&mut self) {
        if !self.done {
            let display = &self.connection.display;
            unsafe { (display.lib.wl_display_cancel_read)(display.raw) }
        }
    }
}

pub(crate) struct DisplayRef(Rc<Display>);

impl DisplayRef {
    pub(in crate::ffi) fn raw(&self) -> *mut WlDisplay {
        self.0.raw
    }
}

impl Connection {
    pub(crate) fn display_ref(&self) -> DisplayRef {
        DisplayRef(Rc::clone(&self.display))
    }

    pub(crate) fn connect(name: Option<&str>) -> Result<Self, WaylandError> {
        let lib = WaylandClient::get().map_err(WaylandError::Library)?;
        let name = name
            .map(CString::new)
            .transpose()
            .map_err(|_| WaylandError::ConnectFailed)?;
        let pointer = name.as_deref().map_or(std::ptr::null(), CStr::as_ptr);
        let raw = unsafe { (lib.wl_display_connect)(pointer.cast::<CChar>()) };
        if raw.is_null() {
            return Err(WaylandError::ConnectFailed);
        }
        Ok(Self {
            display: Rc::new(Display {
                lib,
                raw,
                events: RefCell::new(VecDeque::new()),
                next_id: Cell::new(1),
            }),
        })
    }

    pub(crate) fn fd(&self) -> BorrowedFd<'_> {
        let fd = unsafe { (self.display.lib.wl_display_get_fd)(self.display.raw) };
        unsafe { BorrowedFd::borrow_raw(fd) }
    }

    fn failure(&self) -> WaylandError {
        let display = &self.display;
        let code = unsafe { (display.lib.wl_display_get_error)(display.raw) };
        let mut interface: *const WlInterface = std::ptr::null();
        let mut id = 0u32;
        let protocol = unsafe {
            (display.lib.wl_display_get_protocol_error)(
                display.raw,
                &raw mut interface,
                &raw mut id,
            )
        };
        let reason = if interface.is_null() {
            std::io::Error::from_raw_os_error(code).to_string()
        } else {
            let interface = unsafe { &*interface };
            let name = unsafe { CStr::from_ptr(interface.name.cast()) };
            format!(
                "protocol error {protocol} on {}@{id}",
                name.to_string_lossy()
            )
        };
        WaylandError::Connection(reason)
    }

    pub(crate) fn flush(&self) -> Result<bool, WaylandError> {
        let result = unsafe { (self.display.lib.wl_display_flush)(self.display.raw) };
        if result >= 0 {
            return Ok(true);
        }
        let error = std::io::Error::last_os_error();
        if super::libc::would_block(&error) {
            Ok(false)
        } else {
            Err(self.failure())
        }
    }

    pub(crate) fn prepare_read(&self) -> Result<ReadGuard<'_>, WaylandError> {
        loop {
            let result = unsafe { (self.display.lib.wl_display_prepare_read)(self.display.raw) };
            if result == 0 {
                return Ok(ReadGuard {
                    connection: self,
                    done: false,
                });
            }
            self.dispatch_pending()?;
        }
    }

    pub(crate) fn dispatch_pending(&self) -> Result<(), WaylandError> {
        let result = unsafe { (self.display.lib.wl_display_dispatch_pending)(self.display.raw) };
        if result < 0 {
            Err(self.failure())
        } else {
            Ok(())
        }
    }

    pub(crate) fn roundtrip(&self) -> Result<(), WaylandError> {
        let result = unsafe { (self.display.lib.wl_display_roundtrip)(self.display.raw) };
        if result < 0 {
            Err(self.failure())
        } else {
            Ok(())
        }
    }

    pub(crate) fn take_events(&self) -> Vec<Event> {
        self.display.events.borrow_mut().drain(..).collect()
    }

    pub(crate) fn display_request(&self, opcode: u16) -> Result<Proxy, WaylandError> {
        let display = Proxy {
            display: Rc::clone(&self.display),
            raw: self.display.raw.cast::<WlProxy>(),
            id: ObjectId(0),
            interface: &WL_DISPLAY,
            version: 1,
            owned: false,
        };
        display
            .request(opcode, &[Arg::NewId])?
            .ok_or(WaylandError::NoObject("wl_display child"))
    }
}

pub(crate) struct Proxy {
    display: Rc<Display>,
    raw: *mut WlProxy,
    id: ObjectId,
    interface: &'static Interface,
    version: u32,
    owned: bool,
}

impl fmt::Debug for Proxy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}#{}", self.interface.name, self.id.0)
    }
}

fn signature_args(signature: &CStr) -> Vec<(u8, bool)> {
    let mut args = Vec::new();
    let mut nullable = false;
    for &byte in signature.to_bytes() {
        match byte {
            b'0'..=b'9' => {}
            b'?' => nullable = true,
            kind => {
                args.push((kind, nullable));
                nullable = false;
            }
        }
    }
    args
}

fn signature_since(signature: &CStr) -> u32 {
    let digits: String = signature
        .to_bytes()
        .iter()
        .take_while(|byte| byte.is_ascii_digit())
        .map(|&byte| char::from(byte))
        .collect();
    digits.parse().unwrap_or(1)
}

pub(crate) unsafe fn table<'a, T>(pointer: *const T, length: usize) -> &'a [T] {
    if pointer.is_null() || length == 0 {
        return &[];
    }
    unsafe { std::slice::from_raw_parts(pointer, length) }
}

struct Keep {
    strings: Vec<CString>,
}

impl Proxy {
    pub(in crate::ffi) fn raw(&self) -> *mut WlProxy {
        self.raw
    }

    pub(crate) fn id(&self) -> ObjectId {
        self.id
    }

    pub(crate) fn version(&self) -> u32 {
        self.version
    }

    pub(crate) fn interface(&self) -> &'static Interface {
        self.interface
    }

    fn message(&self, opcode: u16) -> Result<&'static WlMessage, WaylandError> {
        let count = usize::try_from(self.interface.c.method_count).unwrap_or(0);
        if usize::from(opcode) >= count {
            return Err(self.bad(opcode, "no such request"));
        }
        let methods = unsafe { table(self.interface.c.methods, count) };
        Ok(&methods[usize::from(opcode)])
    }

    fn bad(&self, opcode: u16, reason: &'static str) -> WaylandError {
        WaylandError::BadRequest {
            interface: self.interface.name,
            opcode,
            reason,
        }
    }

    pub(crate) fn request(
        &self,
        opcode: u16,
        args: &[Arg<'_>],
    ) -> Result<Option<Proxy>, WaylandError> {
        if self.interface.destructors.get(usize::from(opcode)) == Some(&true) {
            return Err(self.bad(opcode, "a destructor request needs destroy"));
        }
        self.marshal(opcode, args, 0)
    }

    pub(crate) fn destroy(mut self, opcode: u16, args: &[Arg<'_>]) -> Result<(), WaylandError> {
        if self.interface.destructors.get(usize::from(opcode)) != Some(&true) {
            return Err(self.bad(opcode, "not a destructor request"));
        }
        self.marshal(opcode, args, sys::WL_MARSHAL_FLAG_DESTROY)?;
        self.owned = false;
        Ok(())
    }

    fn marshal(
        &self,
        opcode: u16,
        args: &[Arg<'_>],
        flags: u32,
    ) -> Result<Option<Proxy>, WaylandError> {
        let message = self.message(opcode)?;
        let signature = unsafe { CStr::from_ptr(message.signature.cast()) };
        if signature_since(signature) > self.version {
            return Err(self.bad(opcode, "the object's version is too old for the request"));
        }
        let kinds = signature_args(signature);
        let mut expanded: Vec<Arg<'_>> = Vec::with_capacity(kinds.len());
        let mut created: Option<(&'static Interface, u32)> = None;
        for arg in args {
            if let Arg::Bind(interface, version) = arg {
                expanded.push(Arg::Str(Some(interface.name)));
                expanded.push(Arg::Uint(*version));
                expanded.push(Arg::Bind(interface, *version));
                created = Some((interface, *version));
            } else {
                expanded.push(*arg);
            }
        }
        if expanded.len() != kinds.len() {
            return Err(self.bad(opcode, "wrong number of arguments"));
        }
        let mut keep = Keep {
            strings: Vec::new(),
        };
        let mut wire = Vec::with_capacity(kinds.len());
        let types = unsafe { table(message.types, kinds.len()) };
        for (index, (arg, &(kind, nullable))) in expanded.iter().zip(&kinds).enumerate() {
            let typed = types[index];
            let value = match (kind, arg) {
                (b'i', Arg::Int(value)) => WlArgument { i: *value },
                (b'u', Arg::Uint(value)) => WlArgument { u: *value },
                (b's', Arg::Str(text)) => match text {
                    Some(text) => {
                        let text = CString::new(*text)
                            .map_err(|_| self.bad(opcode, "a string has an interior NUL"))?;
                        let pointer = text.as_ptr().cast::<CChar>();
                        keep.strings.push(text);
                        WlArgument { s: pointer }
                    }
                    None if nullable => WlArgument {
                        s: std::ptr::null(),
                    },
                    None => return Err(self.bad(opcode, "a string may not be null")),
                },
                (b'o', Arg::Object(object)) => match object {
                    Some(object) => {
                        if !typed.is_null() && !std::ptr::eq(typed, &raw const object.interface.c) {
                            return Err(self.bad(opcode, "an object has the wrong interface"));
                        }
                        WlArgument { o: object.raw }
                    }
                    None if nullable => WlArgument {
                        o: std::ptr::null_mut(),
                    },
                    None => return Err(self.bad(opcode, "an object may not be null")),
                },
                (b'n', Arg::NewId) if !typed.is_null() => {
                    let interface = unsafe { &*typed.cast::<Interface>() };
                    created = Some((interface, self.version));
                    WlArgument { n: 0 }
                }
                (b'n', Arg::Bind(..)) if typed.is_null() => WlArgument { n: 0 },
                (b'h', Arg::Fd(fd)) => WlArgument { h: fd.as_raw_fd() },
                _ => return Err(self.bad(opcode, "an argument does not match the signature")),
            };
            wire.push(value);
        }
        let (interface, version) = match created {
            Some((interface, version)) => (&raw const interface.c, version),
            None => (std::ptr::null(), self.version),
        };
        let raw = unsafe {
            (self.display.lib.wl_proxy_marshal_array_flags)(
                self.raw,
                u32::from(opcode),
                interface,
                version,
                flags,
                wire.as_mut_ptr(),
            )
        };
        drop(keep);
        let Some((interface, version)) = created else {
            return Ok(None);
        };
        if raw.is_null() {
            return Err(WaylandError::NoObject(interface.name));
        }
        Ok(Some(Proxy::adopt(&self.display, raw, interface, version)))
    }

    fn adopt(
        display: &Rc<Display>,
        raw: *mut WlProxy,
        interface: &'static Interface,
        version: u32,
    ) -> Proxy {
        let id = display.next_id.get();
        display.next_id.set(id + 1);
        unsafe {
            (display.lib.wl_proxy_add_dispatcher)(
                raw,
                Some(dispatch),
                Rc::as_ptr(display).cast::<c_void>(),
                std::ptr::without_provenance_mut(id as usize),
            );
        }
        Proxy {
            display: Rc::clone(display),
            raw,
            id: ObjectId(id),
            interface,
            version,
            owned: true,
        }
    }
}

impl Drop for Proxy {
    fn drop(&mut self) {
        if !self.owned {
            return;
        }
        let destructor = self
            .interface
            .destructors
            .iter()
            .position(|&destructor| destructor);
        if let Some(opcode) = destructor.and_then(|opcode| u16::try_from(opcode).ok())
            && let Ok(message) = self.message(opcode)
        {
            let signature = unsafe { CStr::from_ptr(message.signature.cast()) };
            if signature_args(signature).is_empty() && signature_since(signature) <= self.version {
                unsafe {
                    (self.display.lib.wl_proxy_marshal_array_flags)(
                        self.raw,
                        u32::from(opcode),
                        std::ptr::null(),
                        self.version,
                        sys::WL_MARSHAL_FLAG_DESTROY,
                        std::ptr::null_mut(),
                    );
                }
                return;
            }
        }
        unsafe { (self.display.lib.wl_proxy_destroy)(self.raw) }
    }
}

unsafe fn object_id(lib: &WaylandClient, proxy: *mut WlProxy) -> ObjectId {
    let data = unsafe { (lib.wl_proxy_get_user_data)(proxy) };
    ObjectId(data.addr() as u64)
}

unsafe fn decode(display: &Rc<Display>, message: &WlMessage, args: *mut WlArgument) -> Vec<Value> {
    let signature = unsafe { CStr::from_ptr(message.signature.cast()) };
    let mut values = Vec::new();
    let kinds = signature_args(signature);
    let args = unsafe { table(args, kinds.len()) };
    let types = unsafe { table(message.types, kinds.len()) };
    for (index, (kind, _)) in kinds.into_iter().enumerate() {
        let arg = args[index];
        let value = match kind {
            b'i' => Value::Int(unsafe { arg.i }),
            b'u' => Value::Uint(unsafe { arg.u }),
            b'f' => Value::Fixed(f64::from(unsafe { arg.f }) / 256.0),
            b's' => {
                let pointer = unsafe { arg.s };
                Value::Str(if pointer.is_null() {
                    None
                } else {
                    let text = unsafe { CStr::from_ptr(pointer.cast()) };
                    Some(text.to_string_lossy().into_owned())
                })
            }
            b'o' => {
                let pointer = unsafe { arg.o };
                Value::Object(if pointer.is_null() {
                    None
                } else {
                    Some(unsafe { object_id(display.lib, pointer) })
                })
            }
            b'n' => {
                let pointer = unsafe { arg.o };
                let typed = types[index];
                if pointer.is_null() || typed.is_null() {
                    Value::Object(None)
                } else {
                    let interface = unsafe { &*typed.cast::<Interface>() };
                    let version = unsafe { (display.lib.wl_proxy_get_version)(pointer) };
                    Value::NewId(Proxy::adopt(display, pointer, interface, version))
                }
            }
            b'a' => {
                let pointer = unsafe { arg.a };
                Value::Array(if pointer.is_null() {
                    Vec::new()
                } else {
                    let array = unsafe { &*pointer };
                    if array.size == 0 || array.data.is_null() {
                        Vec::new()
                    } else {
                        unsafe { table(array.data.cast::<u8>(), array.size) }.to_vec()
                    }
                })
            }
            b'h' => {
                let fd = unsafe { arg.h };
                Value::Fd(unsafe { OwnedFd::from_raw_fd(fd) })
            }
            _ => Value::Int(0),
        };
        values.push(value);
    }
    values
}

callback! {
    fn dispatch(
        data: *const c_void,
        target: *mut c_void,
        opcode: u32,
        message: *const WlMessage,
        args: *mut WlArgument,
    ) -> CInt [boundary "wayland dispatcher", fallback 0] {
        unsafe { Rc::increment_strong_count(data.cast::<Display>()) };
        let display = unsafe { Rc::from_raw(data.cast::<Display>()) };
        let object = unsafe { object_id(display.lib, target.cast::<WlProxy>()) };
        let message = unsafe { &*message };
        let args = unsafe { decode(&display, message, args) };
        display.events.borrow_mut().push_back(Event {
            object,
            opcode: u16::try_from(opcode).unwrap_or(u16::MAX),
            args,
        });
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signatures_split_into_arguments() {
        assert_eq!(
            signature_args(c"?oii"),
            vec![(b'o', true), (b'i', false), (b'i', false)]
        );
        assert_eq!(signature_args(c"4iiii").len(), 4);
        assert_eq!(signature_since(c"4iiii"), 4);
        assert_eq!(signature_since(c"usun"), 1);
    }

    #[test]
    fn tables_mark_their_destructors() {
        assert_eq!(WL_SURFACE.destructors.first(), Some(&true));
        assert!(!WL_SURFACE.destructors[1]);
        assert_eq!(WL_SURFACE.c.version, 6);
        assert_eq!(WL_SURFACE.name, "wl_surface");
    }
}
