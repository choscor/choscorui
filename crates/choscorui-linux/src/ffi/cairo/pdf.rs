use super::sys::{CairoPdfMetadata, CairoStatus};
use super::{CairoFailure, Context, Surface, cairo};
use crate::ffi::ctypes::{CUint, c_void};
use crate::ffi::macros::callback;
use std::ffi::CString;

callback! {
    /// # Safety
    ///
    /// Cairo passes the sink that `PdfSurface::new` stored, and `data` is
    /// valid for reads of `length` bytes.
    fn write_pdf(sink: *mut c_void, data: *const u8, length: CUint) -> CairoStatus
        [boundary "cairo PDF stream", fallback CairoStatus::CAIRO_STATUS_WRITE_ERROR]
    {
        // SAFETY: the sink is the boxed vector of the surface, which outlives
        // it, and nothing else refers to the vector while Cairo writes.
        let sink = unsafe { &mut *sink.cast::<Vec<u8>>() };
        if length > 0 {
            // SAFETY: Cairo gives `length` readable bytes for the call.
            sink.extend_from_slice(unsafe { std::slice::from_raw_parts(data, length as usize) });
        }
        CairoStatus::CAIRO_STATUS_SUCCESS
    }
}

struct Sink(*mut Vec<u8>);

impl Drop for Sink {
    fn drop(&mut self) {
        // SAFETY: the box came from `PdfSurface::new`, and its surface is gone,
        // because a surface is dropped before its sink.
        drop(unsafe { Box::from_raw(self.0) });
    }
}

pub(crate) struct PdfSurface {
    surface: Surface<'static>,
    sink: Sink,
}

pub(crate) fn pdf_available() -> bool {
    cairo().is_ok_and(|lib| lib.cairo_pdf_surface_create_for_stream.is_some())
}

impl PdfSurface {
    pub(crate) fn new(width: f64, height: f64, title: &str) -> Result<Self, CairoFailure> {
        let lib = cairo()?;
        let create = lib
            .cairo_pdf_surface_create_for_stream
            .ok_or(CairoFailure::Status)?;
        let title = CString::new(title).map_err(|_| CairoFailure::Status)?;
        let sink = Sink(Box::into_raw(Box::default()));
        // SAFETY: the callback gets the boxed vector, which is freed only
        // after the surface.
        let raw = unsafe { create(Some(write_pdf), sink.0.cast(), width, height) };
        let surface = Surface::checked(lib, raw, 0, 0)?;
        if let Some(describe) = lib.cairo_pdf_surface_set_metadata
            && !title.is_empty()
        {
            // SAFETY: the surface is a live PDF surface, and the title ends
            // with NUL; Cairo copies it.
            unsafe {
                describe(
                    surface.raw,
                    CairoPdfMetadata::CAIRO_PDF_METADATA_TITLE,
                    title.as_ptr().cast(),
                )
            };
        }
        Ok(Self { surface, sink })
    }

    pub(crate) fn surface(&self) -> &Surface<'static> {
        &self.surface
    }

    pub(crate) fn finish(self) -> Result<Vec<u8>, CairoFailure> {
        let lib = cairo()?;
        // SAFETY: the surface is live; the call writes the rest of the file.
        unsafe { (lib.cairo_surface_finish)(self.surface.raw) };
        // SAFETY: the surface is live.
        let status = unsafe { (lib.cairo_surface_status)(self.surface.raw) };
        if status != CairoStatus::CAIRO_STATUS_SUCCESS {
            return Err(CairoFailure::Status);
        }
        // SAFETY: the finished surface writes no more, so this is the only
        // use of the vector.
        Ok(std::mem::take(unsafe { &mut *self.sink.0 }))
    }
}

impl Context<'_> {
    pub(crate) fn show_page(&self) {
        // SAFETY: the context is live.
        unsafe { (self.lib.cairo_show_page)(self.raw) }
    }
}
