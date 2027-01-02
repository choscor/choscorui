use super::com::{E_FAIL, Guid, HResult, Interface, Unknown, created};
use super::direct_write::{
    DWRITE_GLYPH_OFFSET, DWRITE_GLYPH_RUN, DWRITE_MEASURING_MODE_NATURAL, FontFace, Writer,
    run_face,
};
use super::graphics::{DXGI_FORMAT_B8G8R8A8_UNORM, GraphicsDevice, SwapChain};
use super::imaging::Codecs;
use super::macros::{constants, functions, interfaces, structs};
use super::printing::Printout;
use std::cell::Cell;
use std::ffi::c_void;

functions! {
    link "d2d1" {
        fn D2D1CreateFactory(
            factoryType: u32,
            riid: *const Guid,
            pFactoryOptions: *const D2D1_FACTORY_OPTIONS,
            ppIFactory: *mut *mut c_void,
        ) -> HResult;
    }
}

structs! {
    struct D2D_SIZE_F {
        width: f32,
        height: f32,
    }
    struct D2D1_PRINT_CONTROL_PROPERTIES {
        fontSubset: u32,
        rasterDPI: f32,
        colorSpace: u32,
    }
    struct D2D1_FACTORY_OPTIONS {
        debugLevel: u32,
    }
    struct D2D_POINT_2F {
        x: f32,
        y: f32,
    }
    struct D2D_RECT_F {
        left: f32,
        top: f32,
        right: f32,
        bottom: f32,
    }
    #[derive(Eq, PartialEq)]
    struct D2D_RECT_U {
        left: u32,
        top: u32,
        right: u32,
        bottom: u32,
    }
    struct D2D_SIZE_U {
        width: u32,
        height: u32,
    }
    struct D2D1_COLOR_F {
        r: f32,
        g: f32,
        b: f32,
        a: f32,
    }
    struct D2D1_PIXEL_FORMAT {
        format: u32,
        alphaMode: u32,
    }
    struct D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT,
        dpiX: f32,
        dpiY: f32,
        bitmapOptions: u32,
        colorContext: *mut c_void,
    }
    struct D2D1_GRADIENT_STOP {
        position: f32,
        color: D2D1_COLOR_F,
    }
    struct D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
        startPoint: D2D_POINT_2F,
        endPoint: D2D_POINT_2F,
    }
    struct D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
        center: D2D_POINT_2F,
        gradientOriginOffset: D2D_POINT_2F,
        radiusX: f32,
        radiusY: f32,
    }
    struct D2D1_BEZIER_SEGMENT {
        point1: D2D_POINT_2F,
        point2: D2D_POINT_2F,
        point3: D2D_POINT_2F,
    }
    struct D2D1_STROKE_STYLE_PROPERTIES {
        startCap: u32,
        endCap: u32,
        dashCap: u32,
        lineJoin: u32,
        miterLimit: f32,
        dashStyle: u32,
        dashOffset: f32,
    }
    struct D2D1_LAYER_PARAMETERS1 {
        contentBounds: D2D_RECT_F,
        geometricMask: *mut c_void,
        maskAntialiasMode: u32,
        maskTransform: [f32; 6],
        opacity: f32,
        opacityBrush: *mut c_void,
        layerOptions: u32,
    }
    struct D2D1_MAPPED_RECT {
        pitch: u32,
        bits: *mut u8,
    }
}

constants! {
    D2D1_COLOR_SPACE_SRGB: u32 = 1;
    D2D1_PRINT_FONT_SUBSET_MODE_DEFAULT: u32 = 0;
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE: u32 = 0;
    D2D1_ANTIALIAS_MODE_ALIASED: u32 = 1;
    D2D1_ALPHA_MODE_PREMULTIPLIED: u32 = 1;
    D2D1_ALPHA_MODE_IGNORE: u32 = 3;
    D2D1_BITMAP_OPTIONS_NONE: u32 = 0;
    D2D1_BITMAP_OPTIONS_TARGET: u32 = 1;
    D2D1_BITMAP_OPTIONS_CANNOT_DRAW: u32 = 2;
    D2D1_BITMAP_OPTIONS_CPU_READ: u32 = 4;
    D2D1_BORDER_MODE_HARD: u32 = 1;
    D2D1_CAP_STYLE_FLAT: u32 = 0;
    D2D1_CAP_STYLE_SQUARE: u32 = 1;
    D2D1_CAP_STYLE_ROUND: u32 = 2;
    D2D1_COMPOSITE_MODE_SOURCE_OVER: u32 = 0;
    D2D1_FILL_MODE_ALTERNATE: u32 = 0;
    D2D1_FILL_MODE_WINDING: u32 = 1;
    D2D1_LINE_JOIN_BEVEL: u32 = 1;
    D2D1_LINE_JOIN_ROUND: u32 = 2;
    D2D1_LINE_JOIN_MITER_OR_BEVEL: u32 = 3;
    D2D1_DASH_STYLE_SOLID: u32 = 0;
    D2D1_DASH_STYLE_CUSTOM: u32 = 5;
    D2D1_EXTEND_MODE_CLAMP: u32 = 0;
    D2D1_FACTORY_TYPE_SINGLE_THREADED: u32 = 0;
    D2D1_FIGURE_BEGIN_FILLED: u32 = 0;
    D2D1_FIGURE_END_OPEN: u32 = 0;
    D2D1_FIGURE_END_CLOSED: u32 = 1;
    D2D1_GAMMA_2_2: u32 = 0;
    D2D1_GAUSSIANBLUR_PROP_BORDER_MODE: u32 = 2;
    D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION: u32 = 0;
    D2D1_INTERPOLATION_MODE_LINEAR: u32 = 1;
    D2D1_MAP_OPTIONS_READ: u32 = 1;
    D2D1_PROPERTY_TYPE_UNKNOWN: u32 = 0;
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE: u32 = 2;
}

const GAUSSIAN_BLUR: Guid = Guid::parse("1feb6d69-2fe6-4ac9-8c58-1d7f93e7a6a5");
const PRINT_RASTER: f32 = 300.0;
const EVERYWHERE: D2D_RECT_F = D2D_RECT_F {
    left: -f32::MAX,
    top: -f32::MAX,
    right: f32::MAX,
    bottom: f32::MAX,
};

interfaces! {
    interface ID2D1Factory: Unknown = "06152247-6f50-465a-9245-118bfd3b6007" {
        10 => fn CreatePathGeometry(pathGeometry: *mut *mut c_void) -> HResult;
        11 => fn CreateStrokeStyle(
            strokeStyleProperties: *const D2D1_STROKE_STYLE_PROPERTIES,
            dashes: *const f32,
            dashesCount: u32,
            strokeStyle: *mut *mut c_void,
        ) -> HResult;
    }
    interface ID2D1Factory1: ID2D1Factory = "bb12d362-daee-4b9a-aa1d-14ba401cfa1f" {
        17 => fn CreateDevice(dxgiDevice: *mut c_void, d2dDevice: *mut *mut c_void) -> HResult;
    }
    interface ID2D1Device: Unknown = "47dd575d-ac05-4cdd-8049-9b02cd16f44c" {
        4 => fn CreateDeviceContext(options: u32, deviceContext: *mut *mut c_void) -> HResult;
        5 => fn CreatePrintControl(
            wicFactory: *mut c_void,
            documentTarget: *mut c_void,
            printControlProperties: PrintPropertiesPointer,
            printControl: *mut *mut c_void,
        ) -> HResult;
    }
    interface ID2D1PrintControl: Unknown = "2c1d867d-c290-41c8-ae7e-34a98702e9a5" {
        3 => fn AddPage(
            commandList: *mut c_void,
            pageSize: D2D_SIZE_F,
            pagePrintTicketStream: *mut c_void,
            tag1: *mut u64,
            tag2: *mut u64,
        ) -> HResult;
        4 => fn Close() -> HResult;
    }
    interface ID2D1CommandList: Unknown = "b4f34a19-2383-4d76-94f6-ec343657c3dc" {
        5 => fn Close() -> HResult;
    }
    interface ID2D1RenderTarget: Unknown = "2cd90694-12e2-11dc-9fed-001143a055f9" {
        8 => fn CreateSolidColorBrush(
            color: *const D2D1_COLOR_F,
            brushProperties: *const c_void,
            solidColorBrush: *mut *mut c_void,
        ) -> HResult;
        9 => fn CreateGradientStopCollection(
            gradientStops: *const D2D1_GRADIENT_STOP,
            gradientStopsCount: u32,
            colorInterpolationGamma: u32,
            extendMode: u32,
            gradientStopCollection: *mut *mut c_void,
        ) -> HResult;
        10 => fn CreateLinearGradientBrush(
            linearGradientBrushProperties: *const D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
            brushProperties: *const c_void,
            gradientStopCollection: *mut c_void,
            linearGradientBrush: *mut *mut c_void,
        ) -> HResult;
        11 => fn CreateRadialGradientBrush(
            radialGradientBrushProperties: *const D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES,
            brushProperties: *const c_void,
            gradientStopCollection: *mut c_void,
            radialGradientBrush: *mut *mut c_void,
        ) -> HResult;
        16 => fn DrawRectangle(
            rect: *const D2D_RECT_F,
            brush: *mut c_void,
            strokeWidth: f32,
            strokeStyle: *mut c_void,
        );
        17 => fn FillRectangle(rect: *const D2D_RECT_F, brush: *mut c_void);
        22 => fn DrawGeometry(
            geometry: *mut c_void,
            brush: *mut c_void,
            strokeWidth: f32,
            strokeStyle: *mut c_void,
        );
        23 => fn FillGeometry(
            geometry: *mut c_void,
            brush: *mut c_void,
            opacityBrush: *mut c_void,
        );
        26 => fn DrawBitmap(
            bitmap: *mut c_void,
            destinationRectangle: *const D2D_RECT_F,
            opacity: f32,
            interpolationMode: u32,
            sourceRectangle: *const D2D_RECT_F,
        );
        29 => fn DrawGlyphRun(
            baselineOrigin: D2D_POINT_2F,
            glyphRun: *const DWRITE_GLYPH_RUN,
            foregroundBrush: *mut c_void,
            measuringMode: u32,
        );
        30 => fn SetTransform(transform: *const [f32; 6]);
        34 => fn SetTextAntialiasMode(textAntialiasMode: u32);
        41 => fn PopLayer();
        45 => fn PushAxisAlignedClip(clipRect: *const D2D_RECT_F, antialiasMode: u32);
        46 => fn PopAxisAlignedClip();
        47 => fn Clear(clearColor: *const D2D1_COLOR_F);
        48 => fn BeginDraw();
        49 => fn EndDraw(tag1: *mut u64, tag2: *mut u64) -> HResult;
    }
    interface ID2D1DeviceContext: ID2D1RenderTarget = "e8f7fe7a-191c-466d-ad95-975678bda998" {
        57 => fn CreateBitmap(
            size: D2D_SIZE_U,
            sourceData: *const c_void,
            pitch: u32,
            bitmapProperties: *const D2D1_BITMAP_PROPERTIES1,
            bitmap: *mut *mut c_void,
        ) -> HResult;
        62 => fn CreateBitmapFromDxgiSurface(
            surface: *mut c_void,
            bitmapProperties: *const D2D1_BITMAP_PROPERTIES1,
            bitmap: *mut *mut c_void,
        ) -> HResult;
        63 => fn CreateEffect(effectId: *const Guid, effect: *mut *mut c_void) -> HResult;
        67 => fn CreateCommandList(commandList: *mut *mut c_void) -> HResult;
        74 => fn SetTarget(image: *mut c_void);
        83 => fn DrawImage(
            image: ImagePointer,
            targetOffset: *const D2D_POINT_2F,
            imageRectangle: *const D2D_RECT_F,
            interpolationMode: u32,
            compositeMode: u32,
        );
        86 => fn PushLayer(layerParameters: *const D2D1_LAYER_PARAMETERS1, layer: *mut c_void);
    }
    interface ID2D1Bitmap: Unknown = "a2296057-ea42-4099-983b-539fb6505426" {
        8 => fn CopyFromBitmap(
            destPoint: *const c_void,
            bitmap: *mut c_void,
            srcRect: *const D2D_RECT_U,
        ) -> HResult;
        9 => fn CopyFromRenderTarget(
            destPoint: *const c_void,
            renderTarget: *mut c_void,
            srcRect: *const D2D_RECT_U,
        ) -> HResult;
    }
    interface ID2D1Bitmap1: ID2D1Bitmap = "a898a84c-3873-4588-b08b-ebbf978df041" {
        14 => fn Map(options: u32, mappedRect: *mut D2D1_MAPPED_RECT) -> HResult;
        15 => fn Unmap() -> HResult;
    }
    interface ID2D1Brush: Unknown = "2cd906a8-12e2-11dc-9fed-001143a055f9" {}
    interface ID2D1GradientStopCollection: Unknown = "2cd906a7-12e2-11dc-9fed-001143a055f9" {}
    interface ID2D1Image: Unknown = "65019f75-8da2-497c-b32c-dfa34e48ede6" {}
    interface ID2D1Properties: Unknown = "483473d7-cd46-4f9d-9d3a-3112aa80159d" {
        9 => fn SetValue(
            index: u32,
            kind: u32,
            data: *const u8,
            dataSize: u32,
        ) -> HResult;
    }
    interface ID2D1Effect: ID2D1Properties = "28211a43-7d89-476f-8181-2d6159b220ad" {
        14 => fn SetInput(index: u32, input: *mut c_void, invalidate: i32);
        18 => fn GetOutput(outputImage: *mut *mut c_void);
    }
    interface ID2D1StrokeStyle: Unknown = "2cd9069d-12e2-11dc-9fed-001143a055f9" {}
    interface ID2D1PathGeometry: Unknown = "2cd906a5-12e2-11dc-9fed-001143a055f9" {
        17 => fn Open(geometrySink: *mut *mut c_void) -> HResult;
    }
    interface ID2D1GeometrySink: Unknown = "2cd9069f-12e2-11dc-9fed-001143a055f9" {
        3 => fn SetFillMode(fillMode: u32);
        5 => fn BeginFigure(startPoint: D2D_POINT_2F, figureBegin: u32);
        8 => fn EndFigure(figureEnd: u32);
        9 => fn Close() -> HResult;
        10 => fn AddLine(point: D2D_POINT_2F);
        11 => fn AddBezier(bezier: *const D2D1_BEZIER_SEGMENT);
    }
}

#[repr(transparent)]
struct ImagePointer(*mut c_void);

#[cfg(test)]
impl super::checks::CValue for ImagePointer {
    fn value() -> String {
        "static_cast<ID2D1Image*>(nullptr)".to_owned()
    }
}

#[repr(transparent)]
struct PrintPropertiesPointer(*const D2D1_PRINT_CONTROL_PROPERTIES);

#[cfg(test)]
impl super::checks::CValue for PrintPropertiesPointer {
    fn value() -> String {
        "static_cast<const D2D1_PRINT_CONTROL_PROPERTIES*>(nullptr)".to_owned()
    }
}

#[derive(Clone)]
pub(crate) struct Brush(ID2D1Brush);

#[derive(Clone)]
pub(crate) struct Bitmap(ID2D1Bitmap1, u32);

#[derive(Clone)]
pub(crate) struct Geometry(ID2D1PathGeometry);

pub(crate) struct Stroke(ID2D1StrokeStyle);

pub(crate) struct GeometrySink(ID2D1GeometrySink);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum BitmapUse {
    Draw,
    Target,
    TargetCopy,
    Read,
}

pub(crate) struct Page(ID2D1CommandList);

pub(crate) struct PrintControl(ID2D1PrintControl);

impl PrintControl {
    pub(crate) fn add(&self, page: &Page, (width, height): (f32, f32)) -> Result<(), HResult> {
        // SAFETY: the page is closed, and the null arguments select the ticket
        // of the job and no tags.
        unsafe {
            self.0.AddPage(
                page.0.as_raw(),
                D2D_SIZE_F { width, height },
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        }
        .ok()
    }

    pub(crate) fn close(self) -> Result<(), HResult> {
        // SAFETY: the call has no conditions.
        unsafe { self.0.Close() }.ok()
    }
}

pub(crate) struct Canvas {
    device: ID2D1Device,
    factory: ID2D1Factory1,
    context: ID2D1DeviceContext,
    target_alpha: Cell<u32>,
}

fn properties(options: u32, alpha: u32) -> D2D1_BITMAP_PROPERTIES1 {
    D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: alpha,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        bitmapOptions: options,
        ..D2D1_BITMAP_PROPERTIES1::default()
    }
}

impl Canvas {
    pub(crate) fn new(graphics: &GraphicsDevice) -> Result<Self, HResult> {
        let options = D2D1_FACTORY_OPTIONS::default();
        // SAFETY: the arguments are valid for the call.
        let call = |factory: *mut *mut c_void| unsafe {
            D2D1CreateFactory(
                D2D1_FACTORY_TYPE_SINGLE_THREADED,
                &ID2D1Factory1::IID,
                &raw const options,
                factory,
            )
        };
        // SAFETY: a successful call stores a new factory of the type of the
        // identifier.
        let factory: ID2D1Factory1 = unsafe { created(call) }?;
        // SAFETY: the graphics device is live.
        let call = |device: *mut *mut c_void| unsafe {
            factory.CreateDevice(graphics.dxgi.as_raw(), device)
        };
        // SAFETY: a successful call stores a new device.
        let device: ID2D1Device = unsafe { created(call) }?;
        // SAFETY: the result is valid storage.
        let call = |context: *mut *mut c_void| unsafe { device.CreateDeviceContext(0, context) };
        // SAFETY: a successful call stores a new device context.
        let context: ID2D1DeviceContext = unsafe { created(call) }?;
        // SAFETY: the value is one of the modes of Direct2D.
        unsafe { context.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE) };
        Ok(Self {
            device,
            factory,
            context,
            target_alpha: Cell::new(D2D1_ALPHA_MODE_PREMULTIPLIED),
        })
    }

    pub(crate) fn window_target(&self, chain: &SwapChain) -> Result<Bitmap, HResult> {
        let surface = chain.surface()?;
        let properties = properties(
            D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
            D2D1_ALPHA_MODE_IGNORE,
        );
        // SAFETY: the surface and the properties are valid.
        let call = |bitmap: *mut *mut c_void| unsafe {
            self.context.CreateBitmapFromDxgiSurface(
                surface.as_raw(),
                &raw const properties,
                bitmap,
            )
        };
        // SAFETY: a successful call stores a new bitmap.
        unsafe { created(call) }.map(|bitmap| Bitmap(bitmap, D2D1_ALPHA_MODE_IGNORE))
    }

    pub(crate) fn bitmap(
        &self,
        (width, height): (u32, u32),
        pixels: Option<&[u8]>,
        purpose: BitmapUse,
    ) -> Result<Bitmap, HResult> {
        let pitch = width.checked_mul(4).ok_or(E_FAIL)?;
        let length = pitch as usize * height as usize;
        let data = match pixels {
            Some(pixels) if pixels.len() != length => return Err(E_FAIL),
            Some(pixels) => pixels.as_ptr(),
            None => std::ptr::null(),
        };
        let options = match purpose {
            BitmapUse::Draw | BitmapUse::TargetCopy => D2D1_BITMAP_OPTIONS_NONE,
            BitmapUse::Target => D2D1_BITMAP_OPTIONS_TARGET,
            BitmapUse::Read => D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
        };
        let alpha = match purpose {
            BitmapUse::TargetCopy => self.target_alpha.get(),
            _ => D2D1_ALPHA_MODE_PREMULTIPLIED,
        };
        let properties = properties(options, alpha);
        // SAFETY: the data is null or has the stated rows.
        let call = |bitmap: *mut *mut c_void| unsafe {
            self.context.CreateBitmap(
                D2D_SIZE_U { width, height },
                data.cast(),
                pitch,
                &raw const properties,
                bitmap,
            )
        };
        // SAFETY: a successful call stores a new bitmap.
        unsafe { created(call) }.map(|bitmap| Bitmap(bitmap, alpha))
    }

    pub(crate) fn begin(&self, target: &Bitmap) {
        self.target_alpha.set(target.1);
        // SAFETY: the bitmap is a target of the device of this context.
        unsafe { self.context.SetTarget(target.0.as_raw()) };
        // SAFETY: the call has no conditions.
        unsafe { self.context.BeginDraw() };
    }

    pub(crate) fn end(&self) -> Result<(), HResult> {
        // SAFETY: the null arguments ignore the tags.
        let status = unsafe {
            self.context
                .EndDraw(std::ptr::null_mut(), std::ptr::null_mut())
        };
        // SAFETY: a null target releases the bitmap.
        unsafe { self.context.SetTarget(std::ptr::null_mut()) };
        status.ok()
    }

    pub(crate) fn begin_page(&self) -> Result<Page, HResult> {
        // SAFETY: the result is valid storage.
        let call = |list: *mut *mut c_void| unsafe { self.context.CreateCommandList(list) };
        // SAFETY: a successful call stores a new list.
        let list: ID2D1CommandList = unsafe { created(call) }?;
        // SAFETY: the list is a target of the device of this context.
        unsafe { self.context.SetTarget(list.as_raw()) };
        // SAFETY: the call has no conditions.
        unsafe { self.context.BeginDraw() };
        Ok(Page(list))
    }

    pub(crate) fn end_page(&self, page: &Page) -> Result<(), HResult> {
        self.end()?;
        // SAFETY: the list is not the target of a context.
        unsafe { page.0.Close() }.ok()
    }

    pub(crate) fn print_control(&self, printout: &Printout) -> Result<PrintControl, HResult> {
        let properties = D2D1_PRINT_CONTROL_PROPERTIES {
            fontSubset: D2D1_PRINT_FONT_SUBSET_MODE_DEFAULT,
            rasterDPI: PRINT_RASTER,
            colorSpace: D2D1_COLOR_SPACE_SRGB,
        };
        let codecs = Codecs::new()?;
        let call = |control: *mut *mut c_void| {
            // SAFETY: each object is live, and the properties are valid.
            unsafe {
                self.device.CreatePrintControl(
                    codecs.0.as_raw(),
                    printout.target.as_raw(),
                    PrintPropertiesPointer(&raw const properties),
                    control,
                )
            }
        };
        // SAFETY: a successful call stores a new control.
        unsafe { created(call) }.map(PrintControl)
    }

    pub(crate) fn clear(&self, color: D2D1_COLOR_F) {
        // SAFETY: the color is valid for the call.
        unsafe { self.context.Clear(&raw const color) };
    }

    pub(crate) fn set_transform(&self, transform: [f32; 6]) {
        // SAFETY: the transform is valid for the call.
        unsafe { self.context.SetTransform(&raw const transform) };
    }

    pub(crate) fn push_clip(&self, rect: D2D_RECT_F, smooth: bool) {
        let mode = if smooth {
            D2D1_ANTIALIAS_MODE_PER_PRIMITIVE
        } else {
            D2D1_ANTIALIAS_MODE_ALIASED
        };
        // SAFETY: the rectangle is valid for the call.
        unsafe { self.context.PushAxisAlignedClip(&raw const rect, mode) };
    }

    pub(crate) fn pop_clip(&self) {
        // SAFETY: an unbalanced call makes `EndDraw` fail.
        unsafe { self.context.PopAxisAlignedClip() };
    }

    pub(crate) fn push_layer(&self, mask: Option<&Geometry>, opacity: f32) {
        let parameters = D2D1_LAYER_PARAMETERS1 {
            contentBounds: EVERYWHERE,
            geometricMask: mask.map_or(std::ptr::null_mut(), |mask| mask.0.as_raw()),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            opacity,
            ..D2D1_LAYER_PARAMETERS1::default()
        };
        // SAFETY: the parameters are valid for the call, and the context
        // keeps the mask. A null layer comes from the pool of the context.
        unsafe {
            self.context
                .PushLayer(&raw const parameters, std::ptr::null_mut())
        };
    }

    pub(crate) fn pop_layer(&self) {
        // SAFETY: an unbalanced call makes `EndDraw` fail.
        unsafe { self.context.PopLayer() };
    }

    pub(crate) fn solid_brush(&self, color: D2D1_COLOR_F) -> Result<Brush, HResult> {
        // SAFETY: the color and the result are valid for the call.
        let call = |brush: *mut *mut c_void| unsafe {
            self.context
                .CreateSolidColorBrush(&raw const color, std::ptr::null(), brush)
        };
        // SAFETY: a successful call stores a new brush.
        unsafe { created(call) }.map(Brush)
    }

    fn stops(&self, stops: &[D2D1_GRADIENT_STOP]) -> Result<ID2D1GradientStopCollection, HResult> {
        // SAFETY: the stops have the stated count.
        let call = |collection: *mut *mut c_void| unsafe {
            self.context.CreateGradientStopCollection(
                stops.as_ptr(),
                stops.len() as u32,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
                collection,
            )
        };
        // SAFETY: a successful call stores a new collection.
        unsafe { created(call) }
    }

    pub(crate) fn linear_brush(
        &self,
        line: D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
        stops: &[D2D1_GRADIENT_STOP],
    ) -> Result<Brush, HResult> {
        let stops = self.stops(stops)?;
        // SAFETY: the line, the stops, and the result are valid.
        let call = |brush: *mut *mut c_void| unsafe {
            self.context.CreateLinearGradientBrush(
                &raw const line,
                std::ptr::null(),
                stops.as_raw(),
                brush,
            )
        };
        // SAFETY: a successful call stores a new brush.
        unsafe { created(call) }.map(Brush)
    }

    pub(crate) fn radial_brush(
        &self,
        circle: D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES,
        stops: &[D2D1_GRADIENT_STOP],
    ) -> Result<Brush, HResult> {
        let stops = self.stops(stops)?;
        // SAFETY: the circle, the stops, and the result are valid.
        let call = |brush: *mut *mut c_void| unsafe {
            self.context.CreateRadialGradientBrush(
                &raw const circle,
                std::ptr::null(),
                stops.as_raw(),
                brush,
            )
        };
        // SAFETY: a successful call stores a new brush.
        unsafe { created(call) }.map(Brush)
    }

    pub(crate) fn geometry(
        &self,
        fill_mode: u32,
        draw: impl FnOnce(&GeometrySink),
    ) -> Result<Geometry, HResult> {
        // SAFETY: the result is valid storage.
        let call =
            |geometry: *mut *mut c_void| unsafe { self.factory.CreatePathGeometry(geometry) };
        // SAFETY: a successful call stores a new geometry.
        let geometry: ID2D1PathGeometry = unsafe { created(call) }?;
        // SAFETY: the geometry was not open before.
        let call = |sink: *mut *mut c_void| unsafe { geometry.Open(sink) };
        // SAFETY: a successful call stores a new sink.
        let sink: ID2D1GeometrySink = unsafe { created(call) }?;
        // SAFETY: the value is one of the modes of Direct2D.
        unsafe { sink.SetFillMode(fill_mode) };
        let sink = GeometrySink(sink);
        draw(&sink);
        // SAFETY: a wrong sequence of figures makes the call fail.
        unsafe { sink.0.Close() }.ok()?;
        Ok(Geometry(geometry))
    }

    pub(crate) fn stroke_style(
        &self,
        properties: D2D1_STROKE_STYLE_PROPERTIES,
        dashes: &[f32],
    ) -> Result<Stroke, HResult> {
        let properties = D2D1_STROKE_STYLE_PROPERTIES {
            dashStyle: if dashes.is_empty() {
                D2D1_DASH_STYLE_SOLID
            } else {
                D2D1_DASH_STYLE_CUSTOM
            },
            ..properties
        };
        let data = if dashes.is_empty() {
            std::ptr::null()
        } else {
            dashes.as_ptr()
        };
        // SAFETY: the dashes have the stated count.
        let call = |style: *mut *mut c_void| unsafe {
            self.factory
                .CreateStrokeStyle(&raw const properties, data, dashes.len() as u32, style)
        };
        // SAFETY: a successful call stores a new style.
        unsafe { created(call) }.map(Stroke)
    }

    pub(crate) fn fill_rect(&self, rect: D2D_RECT_F, brush: &Brush) {
        // SAFETY: the rectangle and the brush are valid for the call.
        unsafe {
            self.context
                .FillRectangle(&raw const rect, brush.0.as_raw())
        };
    }

    pub(crate) fn stroke_rect(&self, rect: D2D_RECT_F, brush: &Brush, width: f32) {
        // SAFETY: as above, and a null style is a solid line.
        unsafe {
            self.context.DrawRectangle(
                &raw const rect,
                brush.0.as_raw(),
                width,
                std::ptr::null_mut(),
            )
        };
    }

    pub(crate) fn fill(&self, geometry: &Geometry, brush: &Brush) {
        // SAFETY: the geometry is closed, and the brush is valid.
        unsafe {
            self.context
                .FillGeometry(geometry.0.as_raw(), brush.0.as_raw(), std::ptr::null_mut())
        };
    }

    pub(crate) fn stroke(&self, geometry: &Geometry, brush: &Brush, width: f32, style: &Stroke) {
        // SAFETY: the geometry is closed, and the others are valid.
        unsafe {
            self.context.DrawGeometry(
                geometry.0.as_raw(),
                brush.0.as_raw(),
                width,
                style.0.as_raw(),
            )
        };
    }

    pub(crate) fn draw_bitmap(&self, bitmap: &Bitmap, rect: D2D_RECT_F, smooth: bool) {
        // SAFETY: the bitmap belongs to the device of this context.
        unsafe {
            self.context.DrawBitmap(
                bitmap.0.as_raw(),
                &raw const rect,
                1.0,
                u32::from(smooth),
                std::ptr::null(),
            )
        };
    }

    pub(crate) fn draw_blurred(
        &self,
        bitmap: &Bitmap,
        at: D2D_POINT_2F,
        deviation: f32,
    ) -> Result<(), HResult> {
        // SAFETY: the identifier and the result are valid.
        let call =
            |effect: *mut *mut c_void| unsafe { self.context.CreateEffect(&GAUSSIAN_BLUR, effect) };
        // SAFETY: a successful call stores a new effect.
        let effect: ID2D1Effect = unsafe { created(call) }?;
        // SAFETY: the bitmap is an image, and the effect keeps it.
        unsafe { effect.SetInput(0, bitmap.0.as_raw(), 1) };
        let set = |index, value: [u8; 4]| {
            // SAFETY: the value has the stated size.
            unsafe { effect.SetValue(index, D2D1_PROPERTY_TYPE_UNKNOWN, value.as_ptr(), 4) }.ok()
        };
        set(
            D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION,
            deviation.to_ne_bytes(),
        )?;
        set(
            D2D1_GAUSSIANBLUR_PROP_BORDER_MODE,
            D2D1_BORDER_MODE_HARD.to_ne_bytes(),
        )?;
        let call = |output: *mut *mut c_void| {
            // SAFETY: the result is valid storage.
            unsafe { effect.GetOutput(output) };
            HResult(0)
        };
        // SAFETY: the call stores a new reference to the output.
        let output: ID2D1Image = unsafe { created(call) }?;
        // SAFETY: the image and the offset are valid for the call.
        unsafe {
            self.context.DrawImage(
                ImagePointer(output.as_raw()),
                &raw const at,
                std::ptr::null(),
                D2D1_INTERPOLATION_MODE_LINEAR,
                D2D1_COMPOSITE_MODE_SOURCE_OVER,
            )
        };
        Ok(())
    }

    pub(crate) fn draw_glyphs(
        &self,
        writer: &Writer,
        (face, size, has_color): (&FontFace, f32, bool),
        (glyphs, offsets): (&[u16], &[DWRITE_GLYPH_OFFSET]),
        origin: D2D_POINT_2F,
        brush: &Brush,
    ) {
        let count = glyphs.len().min(offsets.len());
        let advances = vec![0.0_f32; count];
        let run = DWRITE_GLYPH_RUN {
            fontFace: face.raw(),
            fontEmSize: size,
            glyphCount: count as u32,
            glyphIndices: glyphs.as_ptr(),
            glyphAdvances: advances.as_ptr(),
            glyphOffsets: offsets.as_ptr(),
            ..DWRITE_GLYPH_RUN::default()
        };
        let colored = has_color
            && writer.color_layers(&run, (origin.x, origin.y), |layer| {
                let color = layer.runColor;
                let own = (layer.paletteIndex != u16::MAX)
                    .then(|| {
                        self.solid_brush(D2D1_COLOR_F {
                            r: color.r,
                            g: color.g,
                            b: color.b,
                            a: color.a,
                        })
                    })
                    .and_then(Result::ok);
                let origin = D2D_POINT_2F {
                    x: layer.baselineOriginX,
                    y: layer.baselineOriginY,
                };
                if run_face(&layer.glyphRun).is_some() {
                    self.draw_run(&layer.glyphRun, origin, own.as_ref().unwrap_or(brush));
                }
            });
        if !colored {
            self.draw_run(&run, origin, brush);
        }
    }

    fn draw_run(&self, run: &DWRITE_GLYPH_RUN, origin: D2D_POINT_2F, brush: &Brush) {
        // SAFETY: the run comes from `draw_glyphs`, where each array has the
        // stated count and the font face is live.
        unsafe {
            self.context
                .DrawGlyphRun(origin, run, brush.0.as_raw(), DWRITE_MEASURING_MODE_NATURAL)
        };
    }

    pub(crate) fn copy_target(&self, into: &Bitmap, region: D2D_RECT_U) -> Result<(), HResult> {
        // SAFETY: the context is a render target without a layer or a clip,
        // or the call fails.
        unsafe {
            into.0
                .CopyFromRenderTarget(std::ptr::null(), self.context.as_raw(), &raw const region)
        }
        .ok()
    }
}

impl Bitmap {
    pub(crate) fn read(
        &self,
        source: &Self,
        (width, height): (u32, u32),
    ) -> Result<Vec<u8>, HResult> {
        // SAFETY: the null arguments select the whole source.
        unsafe {
            self.0
                .CopyFromBitmap(std::ptr::null(), source.0.as_raw(), std::ptr::null())
        }
        .ok()?;
        let mut mapped = D2D1_MAPPED_RECT::default();
        // SAFETY: the result is valid storage.
        unsafe { self.0.Map(D2D1_MAP_OPTIONS_READ, &raw mut mapped) }.ok()?;
        let (row, pitch) = (width as usize * 4, mapped.pitch as usize);
        let mut pixels = Vec::with_capacity(row * height as usize);
        for y in 0..height as usize {
            // SAFETY: the mapped bitmap has this row.
            let start = unsafe { mapped.bits.add(y * pitch) };
            // SAFETY: the row has the stated bytes until `Unmap`.
            pixels.extend_from_slice(unsafe { std::slice::from_raw_parts(start, row) });
        }
        // SAFETY: the bitmap is mapped, and nothing reads it after this.
        let _ = unsafe { self.0.Unmap() };
        Ok(pixels)
    }
}

impl GeometrySink {
    pub(crate) fn begin(&self, point: D2D_POINT_2F) {
        // SAFETY: a wrong sequence of figures makes `Close` fail.
        unsafe { self.0.BeginFigure(point, D2D1_FIGURE_BEGIN_FILLED) };
    }

    pub(crate) fn end(&self, closed: bool) {
        let end = if closed {
            D2D1_FIGURE_END_CLOSED
        } else {
            D2D1_FIGURE_END_OPEN
        };
        // SAFETY: as above.
        unsafe { self.0.EndFigure(end) };
    }

    pub(crate) fn line(&self, point: D2D_POINT_2F) {
        // SAFETY: as above.
        unsafe { self.0.AddLine(point) };
    }

    pub(crate) fn cubic(&self, first: D2D_POINT_2F, second: D2D_POINT_2F, point: D2D_POINT_2F) {
        let segment = D2D1_BEZIER_SEGMENT {
            point1: first,
            point2: second,
            point3: point,
        };
        // SAFETY: as above, and the segment is valid for the call.
        unsafe { self.0.AddBezier(&raw const segment) };
    }
}
