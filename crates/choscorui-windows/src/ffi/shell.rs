use super::clipboard::{path_from_units, path_units, wide};
use super::com::{E_FAIL, E_INVALIDARG, Guid, HResult, Interface, Unknown, created, enter};
use super::imaging::{IStream, create_instance};
use super::macros::{constants, functions, interfaces, structs};
use super::system::{text, wide as wide_text};
use super::window::Hwnd;
use std::ffi::{OsStr, c_void};
use std::path::{Path, PathBuf};

functions! {
    link "kernel32" {
        fn lstrlenW(lpString: *const u16) -> i32;
    }
    link "ole32" {
        fn CoTaskMemFree(pv: *mut c_void);
    }
    link "shell32" {
        fn ILCreateFromPathW(pszPath: *const u16) -> *mut c_void;
        fn ILFree(pidl: *mut c_void);
        fn SHChangeNotify(
            wEventId: i32,
            uFlags: u32,
            dwItem1: *const c_void,
            dwItem2: *const c_void,
        );
        fn SHCreateItemFromParsingName(
            pszPath: *const u16,
            pbc: *mut c_void,
            riid: *const Guid,
            ppv: *mut *mut c_void,
        ) -> HResult;
        fn SHOpenFolderAndSelectItems(
            pidlFolder: *const c_void,
            cidl: u32,
            apidl: *const *const c_void,
            dwFlags: u32,
        ) -> HResult;
        fn ShellExecuteW(
            hwnd: *mut c_void,
            lpOperation: *const u16,
            lpFile: *const u16,
            lpParameters: *const u16,
            lpDirectory: *const u16,
            nShowCmd: i32,
        ) -> *mut c_void;
    }
    link "shlwapi" {
        fn AssocQueryStringW(
            flags: u32,
            str: u32,
            pszAssoc: *const u16,
            pszExtra: *const u16,
            pszOut: *mut u16,
            pcchOut: *mut u32,
        ) -> HResult;
        fn SHCreateMemStream(pInit: *const u8, cbInit: u32) -> *mut c_void;
    }
}

structs! {
    struct COMDLG_FILTERSPEC {
        pszName: *const u16,
        pszSpec: *const u16,
    }
}

constants! {
    ASSOCF_INIT_IGNOREUNKNOWN: u32 = 0x400;
    ASSOCF_IS_PROTOCOL: u32 = 0x1000;
    ASSOCSTR_EXECUTABLE: u32 = 2;
    ASSOCSTR_FRIENDLYAPPNAME: u32 = 4;
    FOF_NOCONFIRMATION: u32 = 0x10;
    FOF_NOERRORUI: u32 = 0x400;
    FOF_SILENT: u32 = 4;
    FOF_WANTNUKEWARNING: u32 = 0x4000;
    FOFX_RECYCLEONDELETE: u32 = 0x8_0000;
    FOS_ALLOWMULTISELECT: u32 = 0x200;
    FOS_FORCEFILESYSTEM: u32 = 0x40;
    FOS_NOCHANGEDIR: u32 = 8;
    FOS_PICKFOLDERS: u32 = 0x20;
    SE_ERR_FNF: usize = 2;
    SE_ERR_NOASSOC: usize = 31;
    SE_ERR_PNF: usize = 3;
    SHCNE_ASSOCCHANGED: u32 = 0x800_0000;
    SIGDN_FILESYSPATH: i32 = 0x8005_8000_u32 as i32;
    SW_SHOWNORMAL: i32 = 1;
}

interfaces! {
    interface IShellItem: Unknown = "43826d1e-e718-42ee-bc55-a1e261c37bfe" {
        5 => fn GetDisplayName(sigdnName: i32, ppszName: *mut *mut u16) -> HResult;
    }
    interface IShellItemArray: Unknown = "b63ea76d-1f85-456f-a19c-48159efa858b" {
        7 => fn GetCount(pdwNumItems: *mut u32) -> HResult;
        8 => fn GetItemAt(dwIndex: u32, ppsi: *mut *mut c_void) -> HResult;
    }
    interface IFileDialog: Unknown = "42f85136-db7e-439c-85f1-e4075d135fc8" {
        3 => fn Show(hwndOwner: *mut c_void) -> HResult;
        4 => fn SetFileTypes(cFileTypes: u32, rgFilterSpec: *const COMDLG_FILTERSPEC) -> HResult;
        9 => fn SetOptions(fos: u32) -> HResult;
        10 => fn GetOptions(pfos: *mut u32) -> HResult;
        12 => fn SetFolder(psi: *mut c_void) -> HResult;
        15 => fn SetFileName(pszName: *const u16) -> HResult;
        17 => fn SetTitle(pszTitle: *const u16) -> HResult;
        18 => fn SetOkButtonLabel(pszText: *const u16) -> HResult;
        20 => fn GetResult(ppsi: *mut *mut c_void) -> HResult;
        22 => fn SetDefaultExtension(pszDefaultExtension: *const u16) -> HResult;
    }
    interface IFileOpenDialog: IFileDialog = "d57c7288-d4ad-4768-be02-9d969532d960" {
        27 => fn GetResults(ppenum: *mut *mut c_void) -> HResult;
    }
    interface IFileOperation: Unknown = "947aab5f-0a5c-4c13-b4d6-4bf7836fc9f8" {
        5 => fn SetOperationFlags(dwOperationFlags: u32) -> HResult;
        18 => fn DeleteItem(psiItem: *mut c_void, pfopsItem: *mut c_void) -> HResult;
        21 => fn PerformOperations() -> HResult;
        22 => fn GetAnyOperationsAborted(pfAnyOperationsAborted: *mut i32) -> HResult;
    }
}

const OPEN_DIALOG: Guid = Guid::parse("dc1c5a9c-e88a-4dde-a5a1-60f82a20aef7");
const SAVE_DIALOG: Guid = Guid::parse("c0b4e2f3-ba21-4773-8dba-335ec946eb8b");
const OPERATION: Guid = Guid::parse("3ad05575-8857-4850-9277-11b85bdb8e09");
const CANCELLED: HResult = HResult(0x8007_04C7_u32 as i32);
const NAME_LENGTH: usize = 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum OpenFailure {
    NoHandler,
    Failed,
}

pub(crate) fn open(target: &OsStr) -> Result<(), OpenFailure> {
    enter();
    let target = wide(target);
    // SAFETY: the target ends with a zero, and each other pointer can be null.
    let code = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            std::ptr::null(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    match code as usize {
        SE_ERR_FNF | SE_ERR_PNF | SE_ERR_NOASSOC => Err(OpenFailure::NoHandler),
        0..=32 => Err(OpenFailure::Failed),
        _ => Ok(()),
    }
}

pub(crate) fn reveal(path: &Path) -> bool {
    enter();
    let path = path_units(path);
    // SAFETY: the path ends with a zero.
    let list = unsafe { ILCreateFromPathW(path.as_ptr()) };
    if list.is_null() {
        return false;
    }
    // SAFETY: the list is live, and no children means the item itself.
    let shown = unsafe { SHOpenFolderAndSelectItems(list, 0, std::ptr::null(), 0) };
    // SAFETY: this function owns the list.
    unsafe { ILFree(list) };
    shown.ok().is_ok()
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Kind<'a> {
    Scheme(&'a str),
    Extension(&'a str),
    Folder,
}

fn handler(kind: Kind<'_>, answer: u32) -> Option<String> {
    let (flags, name) = match kind {
        Kind::Scheme(scheme) => (ASSOCF_IS_PROTOCOL, scheme.to_owned()),
        Kind::Extension(extension) => (ASSOCF_INIT_IGNOREUNKNOWN, format!(".{extension}")),
        Kind::Folder => (0, "Directory".to_owned()),
    };
    let name = wide_text(&name);
    let mut buffer = [0_u16; NAME_LENGTH];
    let mut length = buffer.len() as u32;
    // SAFETY: the name ends with a zero, and the buffer has the stated length.
    unsafe {
        AssocQueryStringW(
            flags,
            answer,
            name.as_ptr(),
            std::ptr::null(),
            buffer.as_mut_ptr(),
            &raw mut length,
        )
    }
    .ok()
    .ok()?;
    Some(text(&buffer)).filter(|text| !text.is_empty())
}

pub(crate) fn handler_name(kind: Kind<'_>) -> Option<String> {
    handler(kind, ASSOCSTR_FRIENDLYAPPNAME)
}

pub(crate) fn handler_program(kind: Kind<'_>) -> Option<PathBuf> {
    handler(kind, ASSOCSTR_EXECUTABLE).map(PathBuf::from)
}

pub(crate) fn handlers_changed() {
    // SAFETY: this event takes no items.
    unsafe {
        SHChangeNotify(
            SHCNE_ASSOCCHANGED as i32,
            0,
            std::ptr::null(),
            std::ptr::null(),
        )
    };
}

fn item(path: &Path) -> Result<IShellItem, HResult> {
    enter();
    let path = path_units(path);
    let call = |item| {
        // SAFETY: the path ends with a zero, and the result is storage.
        unsafe {
            SHCreateItemFromParsingName(path.as_ptr(), std::ptr::null_mut(), &IShellItem::IID, item)
        }
    };
    // SAFETY: a success stores a new reference to the asked interface.
    unsafe { created(call) }
}

pub(super) fn read_stream(bytes: &[u8]) -> Result<IStream, HResult> {
    let length = u32::try_from(bytes.len()).map_err(|_| E_INVALIDARG)?;
    // SAFETY: the bytes have the stated length, and the stream copies them.
    let stream = unsafe { SHCreateMemStream(bytes.as_ptr(), length) };
    // SAFETY: the result is null or a new stream.
    let stream = unsafe { Unknown::from_raw(stream) };
    stream.map(IStream::from_unknown).ok_or(E_FAIL)
}

/// # Safety
///
/// `text` must be a live text that ends with a zero. The caller must own it,
/// and must not use it after this call.
pub(super) unsafe fn take_text(text: *mut u16) -> Vec<u16> {
    // SAFETY: the text ends with a zero.
    let length = unsafe { lstrlenW(text) };
    // SAFETY: the text has the length of the line above.
    let units = unsafe { std::slice::from_raw_parts(text, length as usize) }.to_vec();
    // SAFETY: the caller gives the text to this function.
    unsafe { CoTaskMemFree(text.cast()) };
    units
}

fn path_of(item: &IShellItem) -> Result<PathBuf, HResult> {
    let mut name = std::ptr::null_mut();
    // SAFETY: the result is valid storage.
    unsafe { item.GetDisplayName(SIGDN_FILESYSPATH, &raw mut name) }.ok()?;
    // SAFETY: a success stores a text that the caller owns.
    Ok(path_from_units(&unsafe { take_text(name) }))
}

pub(crate) fn recycle(path: &Path) -> Result<bool, HResult> {
    let item = item(path)?;
    // SAFETY: the shell runs this class in the process.
    let operation: IFileOperation = unsafe { create_instance(&OPERATION) }?;
    let flags = FOF_NOCONFIRMATION
        | FOF_NOERRORUI
        | FOF_SILENT
        | FOF_WANTNUKEWARNING
        | FOFX_RECYCLEONDELETE;
    // SAFETY: the call has no conditions.
    unsafe { operation.SetOperationFlags(flags) }.ok()?;
    // SAFETY: the item is live, and the operation keeps its own reference.
    unsafe { operation.DeleteItem(item.as_raw(), std::ptr::null_mut()) }.ok()?;
    // SAFETY: the call has no conditions.
    unsafe { operation.PerformOperations() }.ok()?;
    let mut aborted = 0;
    // SAFETY: the result is valid storage.
    unsafe { operation.GetAnyOperationsAborted(&raw mut aborted) }.ok()?;
    Ok(aborted == 0)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Choice {
    File,
    Files,
    Folder,
    Save,
}

#[derive(Debug)]
pub(crate) struct FileDialog<'a> {
    pub(crate) choice: Choice,
    pub(crate) title: Option<&'a str>,
    pub(crate) confirm: Option<&'a str>,
    pub(crate) name: Option<&'a str>,
    pub(crate) folder: Option<&'a Path>,
    pub(crate) extensions: &'a [String],
}

impl FileDialog<'_> {
    fn prepare(&self, dialog: &IFileDialog) -> Result<(), HResult> {
        let mut options = 0;
        // SAFETY: the result is valid storage.
        unsafe { dialog.GetOptions(&raw mut options) }.ok()?;
        options |= FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR;
        options |= match self.choice {
            Choice::File | Choice::Save => 0,
            Choice::Files => FOS_ALLOWMULTISELECT,
            Choice::Folder => FOS_PICKFOLDERS,
        };
        // SAFETY: the call has no conditions.
        unsafe { dialog.SetOptions(options) }.ok()?;
        if let Some(title) = self.title.map(wide_text) {
            // SAFETY: the text ends with a zero.
            unsafe { dialog.SetTitle(title.as_ptr()) }.ok()?;
        }
        if let Some(confirm) = self.confirm.map(wide_text) {
            // SAFETY: the text ends with a zero.
            unsafe { dialog.SetOkButtonLabel(confirm.as_ptr()) }.ok()?;
        }
        if let Some(name) = self.name.map(wide_text) {
            // SAFETY: the text ends with a zero.
            unsafe { dialog.SetFileName(name.as_ptr()) }.ok()?;
        }
        if let Some(folder) = self.folder.and_then(|folder| item(folder).ok()) {
            // SAFETY: the folder is live, and the dialog keeps a reference.
            unsafe { dialog.SetFolder(folder.as_raw()) }.ok()?;
        }
        if self.choice != Choice::Folder && !self.extensions.is_empty() {
            self.filter(dialog)?;
        }
        Ok(())
    }

    fn filter(&self, dialog: &IFileDialog) -> Result<(), HResult> {
        let patterns: Vec<String> = self
            .extensions
            .iter()
            .map(|extension| format!("*.{extension}"))
            .collect();
        let patterns = wide_text(&patterns.join(";"));
        let filter = COMDLG_FILTERSPEC {
            pszName: patterns.as_ptr(),
            pszSpec: patterns.as_ptr(),
        };
        // SAFETY: there is one filter, and its texts end with a zero.
        unsafe { dialog.SetFileTypes(1, &raw const filter) }.ok()?;
        let first = wide_text(&self.extensions[0]);
        // SAFETY: the text ends with a zero.
        unsafe { dialog.SetDefaultExtension(first.as_ptr()) }.ok()
    }

    pub(crate) fn run(&self, owner: Option<Hwnd>) -> Result<Vec<PathBuf>, HResult> {
        let class = match self.choice {
            Choice::Save => SAVE_DIALOG,
            _ => OPEN_DIALOG,
        };
        // SAFETY: the shell runs both classes in the process.
        let dialog: IFileDialog = unsafe { create_instance(&class) }?;
        self.prepare(&dialog)?;
        let owner = owner.map_or(std::ptr::null_mut(), Hwnd::raw);
        // SAFETY: the owner is null or a window of this thread.
        match unsafe { dialog.Show(owner) } {
            CANCELLED => return Ok(Vec::new()),
            status => status.ok()?,
        }
        if self.choice != Choice::Files {
            // SAFETY: the result is valid storage.
            let call = |item: *mut *mut c_void| unsafe { dialog.GetResult(item) };
            // SAFETY: a success stores a new reference to an item.
            let item = unsafe { created(call) }?;
            return Ok(vec![path_of(&item)?]);
        }
        let dialog: IFileOpenDialog = dialog.cast()?;
        // SAFETY: the result is valid storage.
        let call = |items: *mut *mut c_void| unsafe { dialog.GetResults(items) };
        // SAFETY: a success stores a new reference to an array.
        let items: IShellItemArray = unsafe { created(call) }?;
        let mut count = 0;
        // SAFETY: the result is valid storage.
        unsafe { items.GetCount(&raw mut count) }.ok()?;
        (0..count)
            .map(|index| {
                // SAFETY: the result is valid storage.
                let call = |item: *mut *mut c_void| unsafe { items.GetItemAt(index, item) };
                // SAFETY: a success stores a new reference to an item.
                path_of(&unsafe { created(call) }?)
            })
            .collect()
    }
}
