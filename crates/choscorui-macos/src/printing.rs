use crate::desktop::{ns_string, shared_application};
use crate::ffi::cf::{CFType, cf_dictionary, cf_mutable_data, cf_string};
use crate::ffi::foundation::ns_data;
use crate::ffi::geometry::{NSPoint, NSRect, NSSize};
use crate::ffi::graphics::{
    CGContextRestoreGState, CGContextSaveGState, CGContextScaleCTM, CGContextTranslateCTM,
};
use crate::ffi::pdf::{
    CGPDFContextBeginPage, CGPDFContextClose, CGPDFContextEndPage, NSPrintInfo, NSPrintOperation,
    PDF_WITH_DATA, PDFDocument, PRINT_ACTUAL_SIZE, PRINT_OPERATION, RUN_OPERATION, SET_JOB_TITLE,
    SET_PAPER_SIZE, kCGPDFContextTitle, pdf_context,
};
use crate::ffi::retained::{Retained, alloc, alloc_init};
use crate::{DesktopError, Pool, paint};
use choscorui_core::PrintJob;

const UNAVAILABLE: DesktopError = DesktopError::AppKitUnavailable;

pub fn pdf(job: &PrintJob) -> Result<Vec<u8>, DesktopError> {
    if job.title.contains('\0') {
        return Err(DesktopError::InvalidText);
    }
    let _pool = Pool::new()?;
    let title = cf_string(&job.title).ok_or(UNAVAILABLE)?;
    let title: &CFType = &title;
    let details = cf_dictionary(&[kCGPDFContextTitle], &[title]).ok_or(UNAVAILABLE)?;
    let data = cf_mutable_data().ok_or(UNAVAILABLE)?;
    let paper = NSRect {
        origin: NSPoint { x: 0.0, y: 0.0 },
        size: NSSize {
            width: job.size.width,
            height: job.size.height,
        },
    };
    let context = pdf_context(&data, paper, &details).ok_or(UNAVAILABLE)?;
    let mut painted = true;
    for page in &job.pages {
        CGPDFContextBeginPage(&context, None);
        CGContextSaveGState(&context);
        CGContextTranslateCTM(&context, 0.0, job.size.height);
        CGContextScaleCTM(&context, 1.0, -1.0);
        painted &= paint::paint_commands(&context, paper, page);
        CGContextRestoreGState(&context);
        CGPDFContextEndPage(&context);
    }
    CGPDFContextClose(&context);
    if painted {
        Ok(data.to_vec())
    } else {
        Err(UNAVAILABLE)
    }
}

fn operation(job: &PrintJob) -> Result<Retained<NSPrintOperation>, DesktopError> {
    let data = ns_data(&pdf(job)?)?;
    let document = PDF_WITH_DATA
        .init(alloc::<PDFDocument>()?, (&data,))
        .ok_or(UNAVAILABLE)?;
    let info = alloc_init::<NSPrintInfo>()?;
    SET_PAPER_SIZE.send(
        &info,
        (NSSize {
            width: job.size.width,
            height: job.size.height,
        },),
    );
    let operation = PRINT_OPERATION
        .send(&document, (Some(&info), PRINT_ACTUAL_SIZE, false))
        .ok_or(UNAVAILABLE)?;
    if !job.title.is_empty() {
        SET_JOB_TITLE.send(&operation, (Some(&*ns_string(&job.title)?),));
    }
    Ok(operation)
}

pub fn print(job: &PrintJob) -> Result<bool, DesktopError> {
    shared_application()?;
    let _pool = Pool::new()?;
    Ok(RUN_OPERATION.send(&*operation(job)?, ()))
}
