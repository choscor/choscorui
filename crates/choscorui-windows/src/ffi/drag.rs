use super::clipboard::{Global, global_bytes};
use super::com::{
    E_FAIL, E_NOINTERFACE, Guid, HResult, Interface, S_OK, Unknown, borrowed, created, enter,
};
use super::imaging::create_instance;
use super::input::drag_bitmap;
use super::macros::{constants, functions, interfaces, structs};
use super::report_callback_panic;
use super::window::{Hwnd, POINT};
use std::cell::Cell;
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

functions! {
    link "ole32" {
        fn RegisterDragDrop(hwnd: *mut c_void, pDropTarget: *mut c_void) -> HResult;
        fn ReleaseStgMedium(pMedium: *mut STGMEDIUM);
        fn RevokeDragDrop(hwnd: *mut c_void) -> HResult;
    }
    link "shell32" {
        fn SHCreateDataObject(
            pidlFolder: *const c_void,
            cidl: u32,
            apidl: *const *const c_void,
            pdtInner: *mut c_void,
            riid: *const Guid,
            ppv: *mut *mut c_void,
        ) -> HResult;
        fn SHDoDragDrop(
            hwnd: *mut c_void,
            pdata: *mut c_void,
            pdsrc: *mut c_void,
            dwEffect: u32,
            pdwEffect: *mut u32,
        ) -> HResult;
    }
}

structs! {
    struct FORMATETC {
        cfFormat: u16,
        ptd: *mut c_void,
        dwAspect: u32,
        lindex: i32,
        tymed: u32,
    }
    struct STGMEDIUM {
        tymed: u32,
        hGlobal: *mut c_void,
        pUnkForRelease: *mut c_void,
    }
    struct SIZE {
        cx: i32,
        cy: i32,
    }
    struct SHDRAGIMAGE {
        sizeDragImage: SIZE,
        ptOffset: POINT,
        hbmpDragImage: *mut c_void,
        crColorKey: u32,
    }
}

constants! {
    DRAGDROP_S_DROP: u32 = 0x0004_0100;
    DROPEFFECT_COPY: u32 = 1;
    DROPEFFECT_LINK: u32 = 4;
    DROPEFFECT_MOVE: u32 = 2;
    DROPEFFECT_NONE: u32 = 0;
    DVASPECT_CONTENT: u32 = 1;
    MK_CONTROL: u32 = 8;
    MK_SHIFT: u32 = 4;
    TYMED_HGLOBAL: u32 = 1;
}

interfaces! {
    interface IDataObject: Unknown = "0000010e-0000-0000-c000-000000000046" {
        3 => fn GetData(pformatetcIn: *mut FORMATETC, pmedium: *mut STGMEDIUM) -> HResult;
        5 => fn QueryGetData(pformatetc: *mut FORMATETC) -> HResult;
        7 => fn SetData(
            pformatetc: *mut FORMATETC,
            pmedium: *mut STGMEDIUM,
            fRelease: i32,
        ) -> HResult;
    }
    interface IDragSourceHelper: Unknown = "de5bf786-477a-11d2-839d-00c04fd918d0" {
        3 => fn InitializeFromBitmap(
            pshdi: *mut SHDRAGIMAGE,
            pDataObject: *mut c_void,
        ) -> HResult;
    }
    interface IDropTargetHelper: Unknown = "4657278b-411b-11d2-839a-00c04fd918d0" {
        3 => fn DragEnter(
            hwndTarget: *mut c_void,
            pDataObject: *mut c_void,
            ppt: *mut POINT,
            dwEffect: u32,
        ) -> HResult;
        4 => fn DragLeave() -> HResult;
        5 => fn DragOver(ppt: *mut POINT, dwEffect: u32) -> HResult;
        6 => fn Drop(pDataObject: *mut c_void, ppt: *mut POINT, dwEffect: u32) -> HResult;
    }
}

const HELPER: Guid = Guid::parse("4657278a-411b-11d2-839a-00c04fd918d0");
const TARGET: Guid = Guid::parse("00000122-0000-0000-c000-000000000046");

fn global(format: u32) -> FORMATETC {
    FORMATETC {
        cfFormat: format as u16,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT,
        lindex: -1,
        tymed: TYMED_HGLOBAL,
    }
}

pub(crate) struct DragData(IDataObject);

impl DragData {
    pub(crate) fn new(payload: &[(u32, Vec<u8>)]) -> Result<Self, HResult> {
        enter();
        let create = |result| {
            // SAFETY: an object without a folder and items is permitted.
            unsafe {
                SHCreateDataObject(
                    std::ptr::null(),
                    0,
                    std::ptr::null(),
                    std::ptr::null_mut(),
                    &IDataObject::IID,
                    result,
                )
            }
        };
        // SAFETY: a success stores a new object.
        let data: IDataObject = unsafe { created(create) }?;
        for (format, bytes) in payload {
            let memory = Global::new(bytes).ok_or(E_FAIL)?;
            let mut medium = STGMEDIUM {
                tymed: TYMED_HGLOBAL,
                hGlobal: memory.as_raw(),
                pUnkForRelease: std::ptr::null_mut(),
            };
            // SAFETY: the format and the medium are valid, and the object
            // owns the block after a success.
            unsafe { data.SetData(&mut global(*format), &raw mut medium, 1) }.ok()?;
            memory.into_raw();
        }
        Ok(Self(data))
    }

    pub(crate) fn has(&self, format: u32) -> bool {
        // SAFETY: the format is valid storage.
        unsafe { self.0.QueryGetData(&mut global(format)) == S_OK }
    }

    pub(crate) fn get(&self, format: u32) -> Option<Vec<u8>> {
        let mut medium = STGMEDIUM::default();
        // SAFETY: the format and the medium are valid storage.
        unsafe { self.0.GetData(&mut global(format), &raw mut medium) }
            .ok()
            .ok()?;
        let bytes = if medium.tymed == TYMED_HGLOBAL {
            // SAFETY: the medium owns a live block.
            unsafe { global_bytes(medium.hGlobal) }
        } else {
            None
        };
        // SAFETY: a success gives the medium to the caller.
        unsafe { ReleaseStgMedium(&raw mut medium) };
        bytes
    }

    fn show_preview(&self, size: (u32, u32), bgra: &[u8]) -> Result<(), HResult> {
        // SAFETY: the helper of the shell runs in this process.
        let helper: IDragSourceHelper = unsafe { create_instance(&HELPER) }?;
        let bitmap = drag_bitmap(size, bgra).ok_or(E_FAIL)?;
        let (width, height) = (size.0 as i32, size.1 as i32);
        let mut image = SHDRAGIMAGE {
            sizeDragImage: SIZE {
                cx: width,
                cy: height,
            },
            ptOffset: POINT {
                x: width / 2,
                y: height / 2,
            },
            hbmpDragImage: bitmap.as_raw(),
            crColorKey: u32::MAX,
        };
        // SAFETY: the image and the object are live, and the helper owns the
        // bitmap after a success.
        unsafe { helper.InitializeFromBitmap(&raw mut image, self.0.as_raw()) }.ok()?;
        bitmap.into_raw();
        Ok(())
    }

    pub(crate) fn drag(
        &self,
        window: Hwnd,
        allowed: u32,
        preview: Option<((u32, u32), Vec<u8>)>,
    ) -> u32 {
        if let Some((size, bgra)) = preview {
            let _ = self.show_preview(size, &bgra);
        }
        let mut effect = DROPEFFECT_NONE;
        // SAFETY: the window and the data are live, and null asks for the
        // default drag source.
        let ended = unsafe {
            SHDoDragDrop(
                window.raw(),
                self.0.as_raw(),
                std::ptr::null_mut(),
                allowed,
                &raw mut effect,
            )
        };
        if ended.0 as u32 == DRAGDROP_S_DROP {
            effect
        } else {
            DROPEFFECT_NONE
        }
    }
}

pub(crate) struct Hover {
    pub(crate) at: POINT,
    pub(crate) keys: u32,
    pub(crate) allowed: u32,
}

pub(crate) trait DropHandler {
    fn enter(&self, data: &DragData, hover: &Hover) -> u32;
    fn over(&self, hover: &Hover) -> u32;
    fn leave(&self);
    fn dropped(&self, data: &DragData, hover: &Hover) -> u32;
}

#[repr(C)]
struct TargetTable {
    query: unsafe extern "system" fn(*mut Target, *const Guid, *mut *mut c_void) -> HResult,
    add: unsafe extern "system" fn(*mut Target) -> u32,
    release: unsafe extern "system" fn(*mut Target) -> u32,
    enter: unsafe extern "system" fn(*mut Target, *mut c_void, u32, POINT, *mut u32) -> HResult,
    over: unsafe extern "system" fn(*mut Target, u32, POINT, *mut u32) -> HResult,
    leave: unsafe extern "system" fn(*mut Target) -> HResult,
    dropped: unsafe extern "system" fn(*mut Target, *mut c_void, u32, POINT, *mut u32) -> HResult,
}

static TARGET_TABLE: TargetTable = TargetTable {
    query,
    add,
    release,
    enter: entered,
    over,
    leave,
    dropped,
};

#[repr(C)]
struct Target {
    table: *const TargetTable,
    count: Cell<u32>,
    window: Hwnd,
    helper: Option<IDropTargetHelper>,
    handler: Rc<dyn DropHandler>,
}

pub(crate) fn accept_drops(window: Hwnd, handler: Rc<dyn DropHandler>) -> Result<(), HResult> {
    enter();
    // SAFETY: the helper of the shell runs in this process.
    let helper = unsafe { create_instance(&HELPER) }.ok();
    let target = Box::into_raw(Box::new(Target {
        table: &raw const TARGET_TABLE,
        count: Cell::new(1),
        window,
        helper,
        handler,
    }));
    // SAFETY: the window and the target are live.
    let registered = unsafe { RegisterDragDrop(window.raw(), target.cast()) };
    // SAFETY: this releases the first reference. The registration has its own.
    unsafe { release(target) };
    registered.ok()
}

pub(crate) fn refuse_drops(window: Hwnd) {
    // SAFETY: the call refuses a window without a target.
    unsafe { RevokeDragDrop(window.raw()) };
}

unsafe extern "system" fn query(
    this: *mut Target,
    iid: *const Guid,
    result: *mut *mut c_void,
) -> HResult {
    // SAFETY: the caller passes a valid identifier.
    let iid = unsafe { *iid };
    let known = iid == TARGET || iid == Unknown::IID;
    let value = if known {
        this.cast()
    } else {
        std::ptr::null_mut()
    };
    // SAFETY: the caller passes valid storage.
    unsafe { result.write(value) };
    if !known {
        return E_NOINTERFACE;
    }
    // SAFETY: the target is live.
    unsafe { add(this) };
    S_OK
}

unsafe extern "system" fn add(this: *mut Target) -> u32 {
    // SAFETY: the caller has a reference, so the target is live.
    let target = unsafe { &*this };
    target.count.set(target.count.get() + 1);
    target.count.get()
}

unsafe extern "system" fn release(this: *mut Target) -> u32 {
    // SAFETY: the caller has a reference, so the target is live.
    let target = unsafe { &*this };
    let left = target.count.get() - 1;
    target.count.set(left);
    if left == 0 {
        // SAFETY: this was the last reference to the box.
        drop(unsafe { Box::from_raw(this) });
    }
    left
}

/// # Safety
///
/// `this` must be a live target, and `effect` must be valid storage.
unsafe fn answer(
    this: *mut Target,
    effect: *mut u32,
    (keys, at): (u32, POINT),
    act: impl FnOnce(&Target, &Hover) -> u32,
) -> HResult {
    // SAFETY: the caller promises a live target.
    let target = unsafe { &*this };
    // SAFETY: the caller promises valid storage.
    let allowed = unsafe { *effect };
    let hover = Hover { at, keys, allowed };
    let chosen = catch_unwind(AssertUnwindSafe(|| act(target, &hover)));
    if chosen.is_err() {
        report_callback_panic("drop target");
    }
    // SAFETY: as above.
    unsafe { effect.write(chosen.unwrap_or(DROPEFFECT_NONE)) };
    S_OK
}

unsafe extern "system" fn entered(
    this: *mut Target,
    data: *mut c_void,
    keys: u32,
    at: POINT,
    effect: *mut u32,
) -> HResult {
    // SAFETY: the caller passes null or a live data object.
    let data: Option<IDataObject> = unsafe { borrowed(data) };
    let act = |target: &Target, hover: &Hover| {
        let Some(data) = data.map(DragData) else {
            return DROPEFFECT_NONE;
        };
        let effect = target.handler.enter(&data, hover);
        if let Some(helper) = &target.helper {
            let mut at = hover.at;
            // SAFETY: the window and the data are live.
            unsafe { helper.DragEnter(target.window.raw(), data.0.as_raw(), &raw mut at, effect) };
        }
        effect
    };
    // SAFETY: the caller passes a live target and valid storage.
    unsafe { answer(this, effect, (keys, at), act) }
}

unsafe extern "system" fn over(
    this: *mut Target,
    keys: u32,
    at: POINT,
    effect: *mut u32,
) -> HResult {
    let act = |target: &Target, hover: &Hover| {
        let effect = target.handler.over(hover);
        if let Some(helper) = &target.helper {
            let mut at = hover.at;
            // SAFETY: the point is valid storage.
            unsafe { helper.DragOver(&raw mut at, effect) };
        }
        effect
    };
    // SAFETY: the caller passes a live target and valid storage.
    unsafe { answer(this, effect, (keys, at), act) }
}

unsafe extern "system" fn leave(this: *mut Target) -> HResult {
    let act = |target: &Target, _: &Hover| {
        target.handler.leave();
        if let Some(helper) = &target.helper {
            // SAFETY: the call has no conditions.
            unsafe { helper.DragLeave() };
        }
        DROPEFFECT_NONE
    };
    let mut effect = DROPEFFECT_NONE;
    // SAFETY: the caller passes a live target.
    unsafe { answer(this, &raw mut effect, (0, POINT::default()), act) }
}

unsafe extern "system" fn dropped(
    this: *mut Target,
    data: *mut c_void,
    keys: u32,
    at: POINT,
    effect: *mut u32,
) -> HResult {
    // SAFETY: the caller passes null or a live data object.
    let data: Option<IDataObject> = unsafe { borrowed(data) };
    let act = |target: &Target, hover: &Hover| {
        let Some(data) = data.map(DragData) else {
            return DROPEFFECT_NONE;
        };
        let effect = target.handler.dropped(&data, hover);
        if let Some(helper) = &target.helper {
            let mut at = hover.at;
            // SAFETY: the data and the point are live.
            unsafe { helper.Drop(data.0.as_raw(), &raw mut at, effect) };
        }
        effect
    };
    // SAFETY: the caller passes a live target and valid storage.
    unsafe { answer(this, effect, (keys, at), act) }
}
