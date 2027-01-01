use super::clipboard::{Global, global_bytes};
use super::com::{E_FAIL, E_NOTIMPL, Guid, HResult, Interface, S_OK, Unknown, created};
use super::imaging::{IStream, create_instance, memory_stream, written};
use super::macros::{constants, functions, interfaces, structs};
use super::object::{Base, Face, Table, object, value};
use super::shell::read_stream;
use super::system::{text, wide};
use super::window::Hwnd;
use std::ffi::c_void;
use std::ops::RangeInclusive;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

functions! {
    link "comdlg32" {
        fn CommDlgExtendedError() -> u32;
        fn PrintDlgW(pPD: *mut PRINTDLGW) -> i32;
    }
    link "ole32" {
        fn CoInitializeEx(pvReserved: *mut c_void, dwCoInit: u32) -> HResult;
        fn CoUninitialize();
    }
    link "prntvpt" {
        fn PTCloseProvider(hProvider: *mut c_void) -> HResult;
        fn PTConvertDevModeToPrintTicket(
            hProvider: *mut c_void,
            cbDevmode: u32,
            pDevmode: *mut DEVMODEW,
            scope: u32,
            pPrintTicket: *mut c_void,
        ) -> HResult;
        fn PTOpenProvider(
            pszPrinterName: *const u16,
            dwVersion: u32,
            phProvider: *mut *mut c_void,
        ) -> HResult;
    }
}

structs! {
    struct DEVMODEW {
        dmDeviceName: [u16; 32],
        dmSpecVersion: u16,
        dmDriverVersion: u16,
        dmSize: u16,
        dmDriverExtra: u16,
        dmFields: u32,
        dmOrientation: i16,
        dmPaperSize: i16,
        dmPaperLength: i16,
        dmPaperWidth: i16,
        dmScale: i16,
        dmCopies: i16,
        dmDefaultSource: i16,
        dmPrintQuality: i16,
        dmColor: i16,
        dmDuplex: i16,
        dmYResolution: i16,
        dmTTOption: i16,
        dmCollate: i16,
        dmFormName: [u16; 32],
        dmLogPixels: u16,
        dmBitsPerPel: u32,
        dmPelsWidth: u32,
        dmPelsHeight: u32,
        dmDisplayFlags: u32,
        dmDisplayFrequency: u32,
        dmICMMethod: u32,
        dmICMIntent: u32,
        dmMediaType: u32,
        dmDitherType: u32,
        dmReserved1: u32,
        dmReserved2: u32,
        dmPanningWidth: u32,
        dmPanningHeight: u32,
    }
    struct PRINTDLGW {
        lStructSize: u32,
        hwndOwner: *mut c_void,
        hDevMode: *mut c_void,
        hDevNames: *mut c_void,
        hDC: *mut c_void,
        Flags: u32,
        nFromPage: u16,
        nToPage: u16,
        nMinPage: u16,
        nMaxPage: u16,
        nCopies: u16,
        hInstance: *mut c_void,
        lCustData: isize,
        lpfnPrintHook: *const c_void,
        lpfnSetupHook: *const c_void,
        lpPrintTemplateName: *const u16,
        lpSetupTemplateName: *const u16,
        hPrintTemplate: *mut c_void,
        hSetupTemplate: *mut c_void,
    }
    struct PrintDocumentPackageStatus {
        JobId: u32,
        CurrentDocument: i32,
        CurrentPage: i32,
        CurrentPageTotal: i32,
        Completion: i32,
        PackageStatus: HResult,
    }
}

constants! {
    COINIT_MULTITHREADED: u32 = 0;
    DMORIENT_LANDSCAPE: i16 = 2;
    DMORIENT_PORTRAIT: i16 = 1;
    DMPAPER_A4: i16 = 9;
    DMPAPER_LETTER: i16 = 1;
    DMPAPER_USER: i16 = 256;
    DM_ORIENTATION: u32 = 1;
    DM_PAPERLENGTH: u32 = 4;
    DM_PAPERSIZE: u32 = 2;
    DM_PAPERWIDTH: u32 = 8;
    PD_HIDEPRINTTOFILE: u32 = 0x10_0000;
    PD_NOSELECTION: u32 = 4;
    PD_PAGENUMS: u32 = 2;
    PD_RETURNDEFAULT: u32 = 0x400;
    PD_USEDEVMODECOPIESANDCOLLATE: u32 = 0x4_0000;
    PrintDocumentPackageCompletion_Canceled: i32 = 2;
    PrintDocumentPackageCompletion_Completed: i32 = 1;
    PrintDocumentPackageCompletion_Failed: i32 = 3;
    kPTJobScope: u32 = 2;
}

interfaces! {
    interface IPrintDocumentPackageTarget: Unknown = "1b8efec4-3019-4c27-964e-367202156906" {
        5 => fn Cancel() -> HResult;
    }
    interface IPrintDocumentPackageTargetFactory: Unknown = "d2959bf7-b31b-4a3d-9600-712eb1335ba4" {
        3 => fn CreateDocumentPackageTargetForPrintJob(
            printerName: *const u16,
            jobName: *const u16,
            jobOutputStream: *mut c_void,
            jobPrintTicketStream: *mut c_void,
            docPackageTarget: *mut *mut c_void,
        ) -> HResult;
    }
    interface IConnectionPointContainer: Unknown = "b196b284-bab4-101a-b69c-00aa00341d07" {
        4 => fn FindConnectionPoint(riid: *const Guid, ppCP: *mut *mut c_void) -> HResult;
    }
    interface IConnectionPoint: Unknown = "b196b286-bab4-101a-b69c-00aa00341d07" {
        5 => fn Advise(pUnkSink: *mut c_void, pdwCookie: *mut u32) -> HResult;
        6 => fn Unadvise(dwCookie: u32) -> HResult;
    }
}

const FACTORY: Guid = Guid::parse("348ef17d-6c81-4982-92b4-ee188a43867a");
const DISPATCH: Guid = Guid::parse("00020400-0000-0000-c000-000000000046");
const STATUS_EVENT: Guid = Guid::parse("ed90c8ad-5c34-4d05-a1ec-0e8a9b3ad7af");
const MILLIMETRE_TENTHS: f64 = 254.0 / 72.0;
const SAME_PAPER: f64 = 2.0;
const A4: (f64, f64) = (595.0, 842.0);
const LETTER: (f64, f64) = (612.0, 792.0);

pub(crate) struct PrintingThread(());

impl PrintingThread {
    pub(crate) fn enter() -> Result<Self, HResult> {
        // SAFETY: the value leaves the apartment when it drops.
        unsafe { CoInitializeEx(std::ptr::null_mut(), COINIT_MULTITHREADED) }.ok()?;
        Ok(Self(()))
    }
}

impl Drop for PrintingThread {
    fn drop(&mut self) {
        // SAFETY: this value entered the apartment.
        unsafe { CoUninitialize() };
    }
}

type Watcher = Sender<PrintDocumentPackageStatus>;
type Watching = Face<Watcher>;

#[repr(C)]
struct WatcherTable {
    base: Base<Watcher>,
    type_info_count: unsafe extern "system" fn(*mut Watching, *mut u32) -> HResult,
    type_info: unsafe extern "system" fn(*mut Watching, u32, u32, *mut *mut c_void) -> HResult,
    names: unsafe extern "system" fn(
        *mut Watching,
        *const Guid,
        *mut *mut u16,
        u32,
        u32,
        *mut i32,
    ) -> HResult,
    invoke: unsafe extern "system" fn(
        *mut Watching,
        i32,
        *const Guid,
        u32,
        u16,
        *mut c_void,
        *mut c_void,
        *mut c_void,
        *mut u32,
    ) -> HResult,
    updated: unsafe extern "system" fn(*mut Watching, *const PrintDocumentPackageStatus) -> HResult,
}

static WATCHER_TABLE: WatcherTable = WatcherTable {
    base: Base::new(),
    type_info_count,
    type_info,
    names,
    invoke,
    updated,
};

unsafe extern "system" fn type_info_count(_this: *mut Watching, _count: *mut u32) -> HResult {
    E_NOTIMPL
}

unsafe extern "system" fn type_info(
    _this: *mut Watching,
    _index: u32,
    _locale: u32,
    _info: *mut *mut c_void,
) -> HResult {
    E_NOTIMPL
}

unsafe extern "system" fn names(
    _this: *mut Watching,
    _iid: *const Guid,
    _names: *mut *mut u16,
    _count: u32,
    _locale: u32,
    _ids: *mut i32,
) -> HResult {
    E_NOTIMPL
}

unsafe extern "system" fn invoke(
    _this: *mut Watching,
    _member: i32,
    _iid: *const Guid,
    _locale: u32,
    _flags: u16,
    _parameters: *mut c_void,
    _result: *mut c_void,
    _exception: *mut c_void,
    _argument: *mut u32,
) -> HResult {
    E_NOTIMPL
}

unsafe extern "system" fn updated(
    this: *mut Watching,
    status: *const PrintDocumentPackageStatus,
) -> HResult {
    // SAFETY: the caller has a reference, so the object is live.
    let sender = unsafe { value(this) };
    // SAFETY: the caller passes a valid status.
    let status = unsafe { *status };
    let _ = sender.send(status);
    S_OK
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Ending {
    Completed,
    Cancelled,
    Failed,
    Silent,
}

pub(crate) struct Paper<'a> {
    pub(crate) printer: &'a str,
    pub(crate) title: &'a str,
    pub(crate) ticket: Option<&'a [u8]>,
    pub(crate) keep: bool,
}

pub(crate) struct Printout {
    pub(super) target: IPrintDocumentPackageTarget,
    output: Option<IStream>,
    statuses: Receiver<PrintDocumentPackageStatus>,
    point: IConnectionPoint,
    cookie: u32,
}

impl Printout {
    pub(crate) fn open(_thread: &PrintingThread, paper: &Paper<'_>) -> Result<Self, HResult> {
        // SAFETY: the print system runs this class in the process.
        let factory: IPrintDocumentPackageTargetFactory = unsafe { create_instance(&FACTORY) }?;
        let (printer, title) = (wide(paper.printer), wide(paper.title));
        let output = paper.keep.then(memory_stream).transpose()?;
        let ticket = paper.ticket.map(read_stream).transpose()?;
        let raw = |stream: &Option<IStream>| {
            let stream = stream.as_ref();
            stream.map_or(std::ptr::null_mut(), Interface::as_raw)
        };
        let call = |target: *mut *mut c_void| {
            // SAFETY: the texts end with a zero, and each stream is null or
            // live.
            unsafe {
                factory.CreateDocumentPackageTargetForPrintJob(
                    printer.as_ptr(),
                    title.as_ptr(),
                    raw(&output),
                    raw(&ticket),
                    target,
                )
            }
        };
        // SAFETY: a success stores a new object.
        let target: IPrintDocumentPackageTarget = unsafe { created(call) }?;
        let points: IConnectionPointContainer = target.cast()?;
        let call = |point: *mut *mut c_void| {
            // SAFETY: the identifier is valid, and the result is storage.
            unsafe { points.FindConnectionPoint(&STATUS_EVENT, point) }
        };
        // SAFETY: a success stores a new reference.
        let point: IConnectionPoint = unsafe { created(call) }?;
        let (sender, statuses) = channel();
        // SAFETY: the table has the methods of both interfaces.
        let table = unsafe { Table::new(&[DISPATCH, STATUS_EVENT], &WATCHER_TABLE) };
        let watcher = object(&[table], sender).ok_or(E_FAIL)?;
        let mut cookie = 0;
        // SAFETY: the watcher is live, and the connection keeps a reference.
        unsafe { point.Advise(watcher.as_raw(), &raw mut cookie) }.ok()?;
        Ok(Self {
            target,
            output,
            statuses,
            point,
            cookie,
        })
    }

    pub(crate) fn cancel(&self) {
        // SAFETY: the call has no conditions.
        unsafe { self.target.Cancel() };
    }

    pub(crate) fn wait(&self, silence: Duration) -> Ending {
        loop {
            let Ok(status) = self.statuses.recv_timeout(silence) else {
                return Ending::Silent;
            };
            let endings = [
                (PrintDocumentPackageCompletion_Completed, Ending::Completed),
                (PrintDocumentPackageCompletion_Canceled, Ending::Cancelled),
                (PrintDocumentPackageCompletion_Failed, Ending::Failed),
            ];
            let ending = endings.iter().find(|(code, _)| *code == status.Completion);
            if let Some((_, ending)) = ending {
                return *ending;
            }
        }
    }

    pub(crate) fn written(&self) -> Result<Vec<u8>, HResult> {
        written(self.output.as_ref().ok_or(E_FAIL)?)
    }
}

impl Drop for Printout {
    fn drop(&mut self) {
        // SAFETY: this value made the connection.
        unsafe { self.point.Unadvise(self.cookie) };
    }
}

fn ticket(printer: &str, settings: &mut [u8]) -> Result<Vec<u8>, HResult> {
    let printer = wide(printer);
    let mut provider = std::ptr::null_mut();
    // SAFETY: the name ends with a zero, and the result is storage.
    unsafe { PTOpenProvider(printer.as_ptr(), 1, &raw mut provider) }.ok()?;
    let mut convert = |stream: &IStream| {
        // SAFETY: the provider, the settings, and the stream are live, and the
        // settings have the stated length.
        unsafe {
            PTConvertDevModeToPrintTicket(
                provider,
                settings.len() as u32,
                settings.as_mut_ptr().cast(),
                kPTJobScope,
                stream.as_raw(),
            )
        }
        .ok()
    };
    let ticket = memory_stream().and_then(|stream| {
        convert(&stream)?;
        written(&stream)
    });
    // SAFETY: this function opened the provider.
    unsafe { PTCloseProvider(provider) };
    ticket
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) struct PrinterChoice {
    pub(crate) printer: String,
    pub(crate) ticket: Vec<u8>,
    pub(crate) pages: Option<RangeInclusive<usize>>,
}

fn choose_paper(settings: &mut [u8], (width, height): (f64, f64)) -> Option<()> {
    let name = std::mem::offset_of!(DEVMODEW, dmOrientation);
    let fields = std::mem::offset_of!(DEVMODEW, dmFields);
    let (short, long) = (width.min(height), width.max(height));
    let is = |paper: (f64, f64)| {
        (paper.0 - short).abs() <= SAME_PAPER && (paper.1 - long).abs() <= SAME_PAPER
    };
    let kind = if is(A4) {
        DMPAPER_A4
    } else if is(LETTER) {
        DMPAPER_LETTER
    } else {
        DMPAPER_USER
    };
    let orientation = if width > height {
        DMORIENT_LANDSCAPE
    } else {
        DMORIENT_PORTRAIT
    };
    let tenths = |points: f64| (points * MILLIMETRE_TENTHS).round() as i16;
    let known = settings.get_mut(fields..)?.first_chunk_mut::<4>()?;
    let changed = DM_ORIENTATION | DM_PAPERSIZE | DM_PAPERLENGTH | DM_PAPERWIDTH;
    *known = (u32::from_ne_bytes(*known) | changed).to_ne_bytes();
    let values = [orientation, kind, tenths(long), tenths(short)];
    let places = settings.get_mut(name..name + 8)?.as_chunks_mut::<2>().0;
    for (place, value) in places.iter_mut().zip(values) {
        *place = value.to_ne_bytes();
    }
    Some(())
}

fn device_name(names: &[u8]) -> Option<String> {
    let units: Vec<u16> = names
        .as_chunks::<2>()
        .0
        .iter()
        .map(|unit| u16::from_ne_bytes(*unit))
        .collect();
    let start = *units.get(1)?;
    Some(text(units.get(usize::from(start)..)?)).filter(|name| !name.is_empty())
}

struct Dialog(PRINTDLGW);

impl Dialog {
    fn new(flags: u32) -> Self {
        Self(PRINTDLGW {
            lStructSize: size_of::<PRINTDLGW>() as u32,
            Flags: flags,
            ..PRINTDLGW::default()
        })
    }

    fn run(&mut self) -> Result<bool, HResult> {
        // SAFETY: the dialog has its size, and its blocks are null or live.
        if unsafe { PrintDlgW(&raw mut self.0) } != 0 {
            return Ok(true);
        }
        // SAFETY: the call has no conditions.
        match unsafe { CommDlgExtendedError() } {
            0 => Ok(false),
            _ => Err(E_FAIL),
        }
    }

    fn settings(&self) -> Option<Vec<u8>> {
        // SAFETY: the block is null or live.
        unsafe { global_bytes(self.0.hDevMode) }
    }

    fn device(&self) -> Option<String> {
        // SAFETY: the block is null or live.
        device_name(&unsafe { global_bytes(self.0.hDevNames) }?)
    }
}

impl Drop for Dialog {
    fn drop(&mut self) {
        for block in [self.0.hDevMode, self.0.hDevNames] {
            // SAFETY: the caller of the dialog owns both blocks.
            drop(unsafe { Global::from_raw(block) });
        }
    }
}

fn usual_settings(paper: (f64, f64)) -> Option<(Global, Global)> {
    let mut usual = Dialog::new(PD_RETURNDEFAULT);
    usual.run().ok().filter(|found| *found)?;
    let mut settings = usual.settings()?;
    choose_paper(&mut settings, paper)?;
    // SAFETY: the block is null or live.
    let names = unsafe { global_bytes(usual.0.hDevNames) }?;
    Some((Global::new(&settings)?, Global::new(&names)?))
}

pub(crate) fn choose_printer(
    owner: Option<Hwnd>,
    pages: usize,
    paper: (f64, f64),
) -> Result<Option<PrinterChoice>, HResult> {
    let mut dialog =
        Dialog::new(PD_NOSELECTION | PD_HIDEPRINTTOFILE | PD_USEDEVMODECOPIESANDCOLLATE);
    dialog.0.hwndOwner = owner.map_or(std::ptr::null_mut(), Hwnd::raw);
    dialog.0.nMinPage = 1;
    dialog.0.nMaxPage = u16::try_from(pages).unwrap_or(u16::MAX);
    (dialog.0.nFromPage, dialog.0.nToPage) = (1, dialog.0.nMaxPage);
    if let Some((settings, names)) = usual_settings(paper) {
        dialog.0.hDevMode = settings.into_raw();
        dialog.0.hDevNames = names.into_raw();
    }
    if !dialog.run()? {
        return Ok(None);
    }
    let printer = dialog.device().ok_or(E_FAIL)?;
    let mut settings = dialog.settings().ok_or(E_FAIL)?;
    let chosen = usize::from(dialog.0.nFromPage)..=usize::from(dialog.0.nToPage);
    Ok(Some(PrinterChoice {
        ticket: ticket(&printer, &mut settings)?,
        printer,
        pages: (dialog.0.Flags & PD_PAGENUMS != 0).then_some(chosen),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chosen(paper: (f64, f64)) -> [i16; 4] {
        let mut settings = vec![0_u8; size_of::<DEVMODEW>() + 40];
        choose_paper(&mut settings, paper).unwrap();
        assert_eq!(settings[72..76], 15_u32.to_ne_bytes());
        assert!(settings[84..].iter().all(|byte| *byte == 0));
        let values = settings[76..84].as_chunks::<2>().0;
        std::array::from_fn(|index| i16::from_ne_bytes(values[index]))
    }

    #[test]
    fn the_dialog_starts_with_the_paper_of_the_job() {
        assert_eq!(chosen((595.0, 842.0)), [1, 9, 2970, 2099]);
        assert_eq!(chosen((792.0, 612.0)), [2, 1, 2794, 2159]);
        assert_eq!(chosen((144.0, 216.0)), [1, 256, 762, 508]);
        assert_eq!(chosen((14_400.0, 72.0)), [2, 256, i16::MAX, 254]);
        assert_eq!(choose_paper(&mut [0; 40], A4), None);
    }

    #[test]
    fn the_printer_name_starts_at_its_offset() {
        let mut units = vec![4_u16, 6, 9, 0, 120, 0];
        units.extend("Máy".encode_utf16().chain([0, 80, 0]));
        let bytes: Vec<u8> = units.iter().flat_map(|unit| unit.to_ne_bytes()).collect();
        assert_eq!(device_name(&bytes).as_deref(), Some("Máy"));
        assert_eq!(device_name(&bytes[..8]), None);
    }
}
