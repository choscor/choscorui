use super::cf::{CFDictionary, CFMutableData, CFString, CfRetained, cf_type};
use super::class::{Obj, objc_class};
use super::foundation::{NSData, NSObject, NSString};
use super::geometry::{NSRect, NSSize};
use super::graphics::CGContext;
use super::msg::{Autoreleased, Init, messages};
use super::sdk::{c_functions, sdk_const};

cf_type!(CGDataConsumer);

#[link(name = "PDFKit", kind = "framework")]
unsafe extern "C" {}

objc_class!(PDFDocument: NSObject);
objc_class!(NSPrintInfo: NSObject);
objc_class!(NSPrintOperation: NSObject);

sdk_const! {
    pub(crate) PRINT_ACTUAL_SIZE: isize = 0, sdk = kPDFPrintPageScaleNone;
}

messages! {
    pub(crate) PDF_WITH_DATA: instance PDFDocument, c"initWithData:",
        (&Obj<NSData>) -> Init<PDFDocument>;
    pub(crate) PRINT_OPERATION: instance PDFDocument,
        c"printOperationForPrintInfo:scalingMode:autoRotate:",
        (Option<&Obj<NSPrintInfo>>, isize, bool) -> Autoreleased<NSPrintOperation>;
    pub(crate) SET_PAPER_SIZE: instance NSPrintInfo, c"setPaperSize:", (NSSize) -> ();
    pub(crate) SET_JOB_TITLE: instance NSPrintOperation, c"setJobTitle:",
        (Option<&Obj<NSString>>) -> ();
    pub(crate) RUN_OPERATION: instance NSPrintOperation, c"runOperation", () -> bool;
}

c_functions! {
    #[link(name = "CoreGraphics", kind = "framework")]
    statics {
        pub(crate) safe static kCGPDFContextTitle: &'static CFString;
    }
    functions {
        safe fn CGDataConsumerCreateWithCFData(
            data: &CFMutableData,
        ) -> Option<CfRetained<CGDataConsumer>>;
        unsafe fn CGPDFContextCreate(
            consumer: &CGDataConsumer,
            media_box: *const NSRect,
            auxiliary: Option<&CFDictionary>,
        ) -> Option<CfRetained<CGContext>>;
        pub(crate) safe fn CGPDFContextBeginPage(context: &CGContext, page: Option<&CFDictionary>);
        pub(crate) safe fn CGPDFContextEndPage(context: &CGContext);
        pub(crate) safe fn CGPDFContextClose(context: &CGContext);
    }
}

pub(crate) fn pdf_context(
    data: &CFMutableData,
    page: NSRect,
    auxiliary: &CFDictionary,
) -> Option<CfRetained<CGContext>> {
    let consumer = CGDataConsumerCreateWithCFData(data)?;
    // SAFETY: the context copies `page` before the call returns and keeps
    // its own reference to the consumer.
    unsafe { CGPDFContextCreate(&consumer, &raw const page, Some(auxiliary)) }
}
