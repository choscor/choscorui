use super::com::{Guid, HResult, Interface, Unknown, created, permit_objects};
use super::macros::{constants, functions, interfaces, structs};
use std::ffi::c_void;

functions! {
    link "ole32" {
        fn CoCreateInstance(
            rclsid: *const Guid,
            pUnkOuter: *mut c_void,
            dwClsContext: u32,
            riid: *const Guid,
            ppv: *mut *mut c_void,
        ) -> HResult;
        fn CreateStreamOnHGlobal(
            hGlobal: *mut c_void,
            fDeleteOnRelease: i32,
            ppstm: *mut *mut c_void,
        ) -> HResult;
        fn GetHGlobalFromStream(pstm: *mut c_void, phglobal: *mut *mut c_void) -> HResult;
    }
}

structs! {
    struct STATSTG {
        pwcsName: *mut u16,
        r#type: u32,
        cbSize: u64,
        mtime: [u32; 2],
        ctime: [u32; 2],
        atime: [u32; 2],
        grfMode: u32,
        grfLocksSupported: u32,
        clsid: Guid,
        grfStateBits: u32,
        reserved: u32,
    }
}

constants! {
    STATFLAG_NONAME: u32 = 1;
    CLSCTX_INPROC_SERVER: u32 = 1;
    WICBitmapDitherTypeNone: u32 = 0;
    WICBitmapEncoderNoCache: u32 = 2;
    WICBitmapPaletteTypeCustom: u32 = 0;
    WICDecodeMetadataCacheOnDemand: u32 = 0;
}

interfaces! {
    interface IStream: Unknown = "0000000c-0000-0000-c000-000000000046" {
        12 => fn Stat(pstatstg: *mut STATSTG, grfStatFlag: u32) -> HResult;
    }
    interface IWICStream: IStream = "135ff860-22b7-4ddf-b0f6-218f4f299a43" {
        16 => fn InitializeFromMemory(pbBuffer: *mut u8, cbBufferSize: u32) -> HResult;
    }
    interface IWICBitmapSource: Unknown = "00000120-a8f2-4877-ba0a-fd2b6645fb94" {
        3 => fn GetSize(puiWidth: *mut u32, puiHeight: *mut u32) -> HResult;
        7 => fn CopyPixels(
            prc: *const c_void,
            cbStride: u32,
            cbBufferSize: u32,
            pbBuffer: *mut u8,
        ) -> HResult;
    }
    interface IWICBitmapFrameDecode: IWICBitmapSource = "3b16811b-6a43-4ec9-a813-3d930c13b940" {}
    interface IWICFormatConverter: IWICBitmapSource = "00000301-a8f2-4877-ba0a-fd2b6645fb94" {
        8 => fn Initialize(
            pISource: *mut c_void,
            dstFormat: *const Guid,
            dither: u32,
            pIPalette: *mut c_void,
            alphaThresholdPercent: f64,
            paletteTranslate: u32,
        ) -> HResult;
    }
    interface IWICBitmapDecoder: Unknown = "9edde9e7-8dee-47ea-99df-e6faf2ed44bf" {
        13 => fn GetFrame(index: u32, ppIBitmapFrame: *mut *mut c_void) -> HResult;
    }
    interface IWICBitmapFrameEncode: Unknown = "00000105-a8f2-4877-ba0a-fd2b6645fb94" {
        3 => fn Initialize(pIEncoderOptions: *mut c_void) -> HResult;
        4 => fn SetSize(uiWidth: u32, uiHeight: u32) -> HResult;
        6 => fn SetPixelFormat(pPixelFormat: *mut Guid) -> HResult;
        10 => fn WritePixels(
            lineCount: u32,
            cbStride: u32,
            cbBufferSize: u32,
            pbPixels: *mut u8,
        ) -> HResult;
        12 => fn Commit() -> HResult;
    }
    interface IWICBitmapEncoder: Unknown = "00000103-a8f2-4877-ba0a-fd2b6645fb94" {
        3 => fn Initialize(pIStream: *mut c_void, cacheOption: u32) -> HResult;
        10 => fn CreateNewFrame(
            ppIFrameEncode: *mut *mut c_void,
            ppIEncoderOptions: *mut *mut c_void,
        ) -> HResult;
        11 => fn Commit() -> HResult;
    }
    interface IWICImagingFactory: Unknown = "ec5ec8a9-c395-4314-9c77-54d7a935ff70" {
        4 => fn CreateDecoderFromStream(
            pIStream: *mut c_void,
            pguidVendor: *const Guid,
            metadataOptions: u32,
            ppIDecoder: *mut *mut c_void,
        ) -> HResult;
        8 => fn CreateEncoder(
            guidContainerFormat: *const Guid,
            pguidVendor: *const Guid,
            ppIEncoder: *mut *mut c_void,
        ) -> HResult;
        10 => fn CreateFormatConverter(ppIFormatConverter: *mut *mut c_void) -> HResult;
        14 => fn CreateStream(ppIWICStream: *mut *mut c_void) -> HResult;
    }
}

const FACTORY: Guid = Guid::parse("cacaf262-9370-4615-a13b-9f5539da4c0a");
const PNG: Guid = Guid::parse("1b7cfaf4-713f-473c-bbcd-6137425faeaf");
const RGBA: Guid = Guid::parse("f5c7ad2d-6a8d-43dd-a7a8-a29935261ae9");
const BGRA: Guid = Guid::parse("6fddc324-4e03-4bfe-b185-3d77768dc90f");

pub(crate) struct Codecs(pub(super) IWICImagingFactory);

pub(crate) struct Frame<'a> {
    source: IWICFormatConverter,
    _stream: IWICStream,
    _bytes: &'a [u8],
}

/// # Safety
///
/// `class` must name a class that runs in this process.
pub(super) unsafe fn create_instance<T: Interface>(class: &Guid) -> Result<T, HResult> {
    permit_objects();
    let create = |result| {
        // SAFETY: the caller names a class, and the other pointers are valid.
        unsafe {
            CoCreateInstance(
                class,
                std::ptr::null_mut(),
                CLSCTX_INPROC_SERVER,
                &T::IID,
                result,
            )
        }
    };
    // SAFETY: a success stores a new reference to the asked interface.
    unsafe { created(create) }
}

impl Codecs {
    pub(crate) fn new() -> Result<Self, HResult> {
        // SAFETY: the codecs of Windows run in this process.
        unsafe { create_instance(&FACTORY) }.map(Self)
    }

    pub(crate) fn first_frame<'a>(&self, bytes: &'a [u8]) -> Result<Frame<'a>, HResult> {
        let length = u32::try_from(bytes.len()).map_err(|_| super::com::E_INVALIDARG)?;
        let create = |result| {
            // SAFETY: the result is valid storage.
            unsafe { self.0.CreateStream(result) }
        };
        // SAFETY: a success stores a new object.
        let stream: IWICStream = unsafe { created(create) }?;
        // SAFETY: the frame keeps the borrow of the bytes and the stream, and
        // a stream over memory only reads for a decoder.
        unsafe { stream.InitializeFromMemory(bytes.as_ptr().cast_mut(), length) }.ok()?;
        let create = |result| {
            // SAFETY: the stream is live, and null asks for any decoder.
            unsafe {
                self.0.CreateDecoderFromStream(
                    stream.as_raw(),
                    std::ptr::null(),
                    WICDecodeMetadataCacheOnDemand,
                    result,
                )
            }
        };
        // SAFETY: a success stores a new object.
        let decoder: IWICBitmapDecoder = unsafe { created(create) }?;
        let create = |result| {
            // SAFETY: the result is valid storage.
            unsafe { decoder.GetFrame(0, result) }
        };
        // SAFETY: a success stores a new object.
        let frame: IWICBitmapFrameDecode = unsafe { created(create) }?;
        let create = |result| {
            // SAFETY: the result is valid storage.
            unsafe { self.0.CreateFormatConverter(result) }
        };
        // SAFETY: a success stores a new object.
        let source: IWICFormatConverter = unsafe { created(create) }?;
        // SAFETY: the frame is live, and no palette is necessary.
        unsafe {
            source.Initialize(
                frame.as_raw(),
                &RGBA,
                WICBitmapDitherTypeNone,
                std::ptr::null_mut(),
                0.0,
                WICBitmapPaletteTypeCustom,
            )
        }
        .ok()?;
        Ok(Frame {
            source,
            _stream: stream,
            _bytes: bytes,
        })
    }

    pub(crate) fn encode_png(
        &self,
        (width, height): (u32, u32),
        bgra: &mut [u8],
    ) -> Result<Vec<u8>, HResult> {
        let length = u32::try_from(bgra.len()).map_err(|_| super::com::E_INVALIDARG)?;
        if u64::from(width) * u64::from(height) * 4 != u64::from(length) {
            return Err(super::com::E_INVALIDARG);
        }
        let stream = memory_stream()?;
        let create = |result| {
            // SAFETY: null asks for any encoder.
            unsafe { self.0.CreateEncoder(&PNG, std::ptr::null(), result) }
        };
        // SAFETY: a success stores a new object.
        let encoder: IWICBitmapEncoder = unsafe { created(create) }?;
        // SAFETY: the stream is live.
        unsafe { encoder.Initialize(stream.as_raw(), WICBitmapEncoderNoCache) }.ok()?;
        let create = |result| {
            // SAFETY: the options are not necessary.
            unsafe { encoder.CreateNewFrame(result, std::ptr::null_mut()) }
        };
        // SAFETY: a success stores a new object.
        let frame: IWICBitmapFrameEncode = unsafe { created(create) }?;
        // SAFETY: null asks for the default options.
        unsafe { frame.Initialize(std::ptr::null_mut()) }.ok()?;
        // SAFETY: the frame is ready.
        unsafe { frame.SetSize(width, height) }.ok()?;
        let mut format = BGRA;
        // SAFETY: the format is valid storage.
        unsafe { frame.SetPixelFormat(&raw mut format) }.ok()?;
        if format != BGRA {
            return Err(super::com::E_FAIL);
        }
        // SAFETY: the rows are inside the pixels.
        unsafe { frame.WritePixels(height, width * 4, length, bgra.as_mut_ptr()) }.ok()?;
        // SAFETY: the frame has all its rows.
        unsafe { frame.Commit() }.ok()?;
        // SAFETY: the encoder has its frame.
        unsafe { encoder.Commit() }.ok()?;
        written(&stream)
    }
}

pub(super) fn memory_stream() -> Result<IStream, HResult> {
    let create = |result| {
        // SAFETY: null asks for new memory that the stream owns.
        unsafe { CreateStreamOnHGlobal(std::ptr::null_mut(), 1, result) }
    };
    // SAFETY: a success stores a new object.
    unsafe { created(create) }
}

pub(super) fn written(stream: &IStream) -> Result<Vec<u8>, HResult> {
    let mut status = STATSTG::default();
    // SAFETY: the status is valid storage, and the flag asks for no name.
    unsafe { stream.Stat(&raw mut status, STATFLAG_NONAME) }.ok()?;
    let mut memory = std::ptr::null_mut();
    // SAFETY: the stream came from CreateStreamOnHGlobal.
    unsafe { GetHGlobalFromStream(stream.as_raw(), &raw mut memory) }.ok()?;
    // SAFETY: the stream keeps the block.
    let mut bytes = unsafe { super::clipboard::global_bytes(memory) }.ok_or(super::com::E_FAIL)?;
    bytes.truncate(status.cbSize as usize);
    Ok(bytes)
}

impl Frame<'_> {
    pub(crate) fn size(&self) -> Result<(u32, u32), HResult> {
        let (mut width, mut height) = (0, 0);
        // SAFETY: both numbers are valid storage.
        unsafe { self.source.GetSize(&raw mut width, &raw mut height) }.ok()?;
        Ok((width, height))
    }

    pub(crate) fn rgba(&self) -> Result<Vec<u8>, HResult> {
        let (width, height) = self.size()?;
        let mut pixels = vec![0_u8; width as usize * height as usize * 4];
        let length = u32::try_from(pixels.len()).map_err(|_| super::com::E_INVALIDARG)?;
        // SAFETY: the pixels have the stated size, and null asks for all rows.
        unsafe {
            self.source
                .CopyPixels(std::ptr::null(), width * 4, length, pixels.as_mut_ptr())
        }
        .ok()?;
        Ok(pixels)
    }
}
