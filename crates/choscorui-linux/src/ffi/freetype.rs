use super::ctypes::{CChar, CInt, CLong, CUint};
use super::macros::{c_consts, libraries, opaque_types};
use std::ffi::{CStr, CString};
use std::sync::{Mutex, MutexGuard, OnceLock};

opaque_types! {
    pub(crate) FtLibraryRec = "struct FT_LibraryRec_";
    pub(crate) FtFaceRec = "struct FT_FaceRec_";
}

libraries! {
    pub(crate) struct FreeType {
        library: "libfreetype",
        sonames: ["libfreetype.so.6"],
        headers: ["ft2build.h", "freetype/freetype.h"],
        pkg_config: "freetype2",
        package: "libfreetype-dev",
        functions {
            fn FT_Init_FreeType(library: *mut *mut FtLibraryRec) -> CInt;
            fn FT_New_Face(
                library: *mut FtLibraryRec,
                path: *const CChar,
                index: CLong,
                face: *mut *mut FtFaceRec,
            ) -> CInt;
            fn FT_Done_Face(face: *mut FtFaceRec) -> CInt;
            fn FT_Set_Char_Size(
                face: *mut FtFaceRec,
                width: CLong,
                height: CLong,
                horizontal: CUint,
                vertical: CUint,
            ) -> CInt;
            fn FT_Get_Postscript_Name(face: *mut FtFaceRec) -> *const CChar;
        }
    }
}

c_consts! {
    pub(crate) fn constants;
    pub(crate) const FT_LOAD_NO_HINTING: CInt = 2;
}

struct Shared {
    library: *mut FtLibraryRec,
    lock: Mutex<()>,
}

unsafe impl Send for Shared {}
unsafe impl Sync for Shared {}

fn shared() -> Option<&'static Shared> {
    static SHARED: OnceLock<Option<Shared>> = OnceLock::new();
    SHARED
        .get_or_init(|| {
            let lib = FreeType::get().ok()?;
            let mut library = std::ptr::null_mut();
            let error = unsafe { (lib.FT_Init_FreeType)(&raw mut library) };
            (error == 0 && !library.is_null()).then(|| Shared {
                library,
                lock: Mutex::new(()),
            })
        })
        .as_ref()
}

pub(crate) fn lock() -> Option<MutexGuard<'static, ()>> {
    let shared = shared()?;
    Some(
        shared
            .lock
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()),
    )
}

pub(crate) unsafe fn release_face(face: *mut FtFaceRec) {
    let Ok(lib) = FreeType::get() else {
        return;
    };
    let _guard = lock();
    unsafe { (lib.FT_Done_Face)(face) };
}

pub(crate) struct FtFace {
    raw: *mut FtFaceRec,
}

impl FtFace {
    pub(crate) fn open(path: &str, index: i64) -> Option<Self> {
        let lib = FreeType::get().ok()?;
        let shared = shared()?;
        let path = CString::new(path).ok()?;
        let mut raw = std::ptr::null_mut();
        let error = {
            let _guard = lock();
            unsafe { (lib.FT_New_Face)(shared.library, path.as_ptr().cast(), index, &raw mut raw) }
        };
        (error == 0 && !raw.is_null()).then_some(Self { raw })
    }

    pub(crate) fn set_pixel_size(&self, pixels: f64) -> bool {
        let Ok(lib) = FreeType::get() else {
            return false;
        };
        let size = (pixels * 64.0).round() as CLong;
        let error = unsafe { (lib.FT_Set_Char_Size)(self.raw, 0, size, 72, 72) };
        error == 0
    }

    pub(crate) fn postscript_name(&self) -> Option<String> {
        let lib = FreeType::get().ok()?;
        let name = unsafe { (lib.FT_Get_Postscript_Name)(self.raw) };
        if name.is_null() {
            return None;
        }
        let name = unsafe { CStr::from_ptr(name.cast()) };
        Some(name.to_string_lossy().into_owned())
    }

    pub(crate) fn as_raw(&self) -> *mut FtFaceRec {
        self.raw
    }

    pub(crate) fn into_raw(self) -> *mut FtFaceRec {
        let raw = self.raw;
        std::mem::forget(self);
        raw
    }
}

impl Drop for FtFace {
    fn drop(&mut self) {
        unsafe { release_face(self.raw) }
    }
}
