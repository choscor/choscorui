pub(crate) mod pdf;
pub(crate) mod sys;

use super::ctypes::{CInt, CUlong, c_void};
use super::freetype::FtFace;
use super::macros::callback;
use choscorui_core::{FillRule, LineCap, LineJoin};
use std::marker::PhantomData;
use std::ops::Range;
use sys::{
    Cairo, CairoAntialias, CairoExtend, CairoFillRule, CairoFilter, CairoFontFaceRaw,
    CairoFontOptionsRaw, CairoFormat, CairoGlyph, CairoHintMetrics, CairoHintStyle, CairoLineCap,
    CairoLineJoin, CairoMatrix, CairoOperator, CairoPatternRaw, CairoRaw, CairoStatus,
    CairoSurfaceRaw, CairoUserDataKey,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum CairoFailure {
    Library(super::dl::LoadError),
    BadSize,
    Status,
}

fn cairo() -> Result<&'static Cairo, CairoFailure> {
    Cairo::get().map_err(CairoFailure::Library)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Format {
    Argb32,
}

impl Format {
    fn raw(self) -> CairoFormat {
        match self {
            Self::Argb32 => CairoFormat::CAIRO_FORMAT_ARGB32,
        }
    }

    pub(crate) fn stride_for_width(self, width: u32) -> Option<usize> {
        let lib = cairo().ok()?;
        let width = CInt::try_from(width).ok()?;
        // SAFETY: plain computation on integers.
        let stride = unsafe { (lib.cairo_format_stride_for_width)(self.raw(), width) };
        usize::try_from(stride).ok()
    }
}

pub(crate) struct Surface<'a> {
    raw: *mut CairoSurfaceRaw,
    width: usize,
    height: usize,
    _data: PhantomData<&'a mut [u8]>,
}

impl Surface<'static> {
    pub(crate) fn new(format: Format, width: u32, height: u32) -> Result<Self, CairoFailure> {
        let lib = cairo()?;
        let (Ok(w), Ok(h)) = (CInt::try_from(width), CInt::try_from(height)) else {
            return Err(CairoFailure::BadSize);
        };
        // SAFETY: plain constructor; an error gives an inert surface whose
        // status is checked below.
        let raw = unsafe { (lib.cairo_image_surface_create)(format.raw(), w, h) };
        Self::checked(lib, raw, width as usize, height as usize)
    }

    pub(crate) fn from_pixels(
        pixels: &[u8],
        width: u32,
        height: u32,
    ) -> Result<Self, CairoFailure> {
        let surface = Self::new(Format::Argb32, width, height)?;
        let lib = cairo()?;
        let row = width as usize * 4;
        if pixels.len() < row * height as usize {
            return Err(CairoFailure::BadSize);
        }
        // SAFETY: the surface is live; nothing has drawn to it yet.
        unsafe { (lib.cairo_surface_flush)(surface.raw) };
        // SAFETY: the surface is a live image surface.
        let data = unsafe { (lib.cairo_image_surface_get_data)(surface.raw) };
        // SAFETY: as above.
        let stride = unsafe { (lib.cairo_image_surface_get_stride)(surface.raw) } as usize;
        if data.is_null() || stride < row {
            return Err(CairoFailure::Status);
        }
        // SAFETY: Cairo owns `stride * height` bytes at `data` while the
        // surface lives, and no other reference to them exists.
        let target = unsafe { std::slice::from_raw_parts_mut(data, stride * height as usize) };
        for (y, source) in pixels.chunks_exact(row).take(height as usize).enumerate() {
            target[y * stride..y * stride + row].copy_from_slice(source);
        }
        // SAFETY: the surface is live; the call tells Cairo of the write.
        unsafe { (lib.cairo_surface_mark_dirty)(surface.raw) };
        Ok(surface)
    }
}

impl<'a> Surface<'a> {
    pub(crate) fn for_data(
        data: &'a mut [u8],
        format: Format,
        width: u32,
        height: u32,
        stride: usize,
    ) -> Result<Self, CairoFailure> {
        let lib = cairo()?;
        let minimum = format
            .stride_for_width(width)
            .ok_or(CairoFailure::BadSize)?;
        let fits = stride >= minimum
            && stride.is_multiple_of(4)
            && stride
                .checked_mul(height as usize)
                .is_some_and(|len| len <= data.len());
        let (Ok(w), Ok(h), Ok(s)) = (
            CInt::try_from(width),
            CInt::try_from(height),
            CInt::try_from(stride),
        ) else {
            return Err(CairoFailure::BadSize);
        };
        if !fits {
            return Err(CairoFailure::BadSize);
        }
        // SAFETY: `data` holds `stride * height` bytes and stays borrowed
        // for `'a`, which the surface cannot outlive.
        let raw = unsafe {
            (lib.cairo_image_surface_create_for_data)(data.as_mut_ptr(), format.raw(), w, h, s)
        };
        Self::checked(lib, raw, width as usize, height as usize)
    }

    fn checked(
        lib: &Cairo,
        raw: *mut CairoSurfaceRaw,
        width: usize,
        height: usize,
    ) -> Result<Self, CairoFailure> {
        let surface = Self {
            raw,
            width,
            height,
            _data: PhantomData,
        };
        // SAFETY: Cairo constructors never return null; the status of an
        // error surface reports the failure.
        let status = unsafe { (lib.cairo_surface_status)(raw) };
        if status == CairoStatus::CAIRO_STATUS_SUCCESS {
            Ok(surface)
        } else {
            Err(CairoFailure::Status)
        }
    }

    pub(crate) fn width(&self) -> usize {
        self.width
    }

    pub(crate) fn height(&self) -> usize {
        self.height
    }

    pub(crate) fn copy_rows(&self, rows: Range<usize>, columns: Range<usize>, out: &mut Vec<u8>) {
        let Ok(lib) = cairo() else {
            return;
        };
        if rows.end > self.height || columns.end > self.width * 4 || columns.start > columns.end {
            return;
        }
        // SAFETY: the surface is live.
        unsafe { (lib.cairo_surface_flush)(self.raw) };
        // SAFETY: the surface is a live image surface.
        let data = unsafe { (lib.cairo_image_surface_get_data)(self.raw) };
        // SAFETY: as above.
        let stride = unsafe { (lib.cairo_image_surface_get_stride)(self.raw) } as usize;
        if data.is_null() {
            return;
        }
        // SAFETY: the surface memory holds `stride * height` bytes while it
        // lives; after the flush, Cairo does not write it during the read.
        let bytes = unsafe { std::slice::from_raw_parts(data, stride * self.height) };
        for row in rows {
            out.extend_from_slice(&bytes[row * stride + columns.start..row * stride + columns.end]);
        }
    }
}

impl Drop for Surface<'_> {
    fn drop(&mut self) {
        if let Ok(lib) = cairo() {
            // SAFETY: the surface finishes writing before it is freed, so
            // a caller's buffer is complete when the borrow ends.
            unsafe { (lib.cairo_surface_flush)(self.raw) };
            // SAFETY: `self` owns one reference to the live surface.
            unsafe { (lib.cairo_surface_destroy)(self.raw) };
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Filter {
    Nearest,
    Bilinear,
}

pub(crate) struct Pattern {
    raw: *mut CairoPatternRaw,
}

impl Pattern {
    fn checked(lib: &Cairo, raw: *mut CairoPatternRaw) -> Option<Self> {
        let pattern = Self { raw };
        // SAFETY: Cairo constructors never return null; an error pattern
        // reports its status.
        let status = unsafe { (lib.cairo_pattern_status)(raw) };
        (status == CairoStatus::CAIRO_STATUS_SUCCESS).then_some(pattern)
    }

    pub(crate) fn linear(start: (f64, f64), end: (f64, f64)) -> Option<Self> {
        let lib = cairo().ok()?;
        // SAFETY: plain constructor.
        let raw = unsafe { (lib.cairo_pattern_create_linear)(start.0, start.1, end.0, end.1) };
        let pattern = Self::checked(lib, raw)?;
        pattern.set_extend(lib, CairoExtend::CAIRO_EXTEND_PAD);
        Some(pattern)
    }

    pub(crate) fn radial(center: (f64, f64), radius: f64) -> Option<Self> {
        let lib = cairo().ok()?;
        // SAFETY: plain constructor.
        let raw = unsafe {
            (lib.cairo_pattern_create_radial)(center.0, center.1, 0.0, center.0, center.1, radius)
        };
        let pattern = Self::checked(lib, raw)?;
        pattern.set_extend(lib, CairoExtend::CAIRO_EXTEND_PAD);
        Some(pattern)
    }

    pub(crate) fn image(surface: &Surface<'static>, filter: Filter, pad: bool) -> Option<Self> {
        let lib = cairo().ok()?;
        // SAFETY: the surface is live; the pattern takes a reference.
        let raw = unsafe { (lib.cairo_pattern_create_for_surface)(surface.raw) };
        let pattern = Self::checked(lib, raw)?;
        let filter = match filter {
            Filter::Nearest => CairoFilter::CAIRO_FILTER_NEAREST,
            Filter::Bilinear => CairoFilter::CAIRO_FILTER_BILINEAR,
        };
        // SAFETY: the pattern is live.
        unsafe { (lib.cairo_pattern_set_filter)(pattern.raw, filter) };
        pattern.set_extend(
            lib,
            if pad {
                CairoExtend::CAIRO_EXTEND_PAD
            } else {
                CairoExtend::CAIRO_EXTEND_NONE
            },
        );
        Some(pattern)
    }

    fn set_extend(&self, lib: &Cairo, extend: CairoExtend) {
        // SAFETY: the pattern is live.
        unsafe { (lib.cairo_pattern_set_extend)(self.raw, extend) };
    }

    pub(crate) fn add_stop(&self, offset: f64, [red, green, blue, alpha]: [f64; 4]) {
        if let Ok(lib) = cairo() {
            // SAFETY: the pattern is live.
            unsafe {
                (lib.cairo_pattern_add_color_stop_rgba)(self.raw, offset, red, green, blue, alpha)
            };
        }
    }
}

impl Drop for Pattern {
    fn drop(&mut self) {
        if let Ok(lib) = cairo() {
            // SAFETY: `self` owns one reference to the live pattern.
            unsafe { (lib.cairo_pattern_destroy)(self.raw) };
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) enum HintStyle {
    None,
    Slight,
    Medium,
    Full,
}

pub(crate) struct FontOptions {
    raw: *mut CairoFontOptionsRaw,
}

impl FontOptions {
    pub(crate) fn new(hint: HintStyle) -> Option<Self> {
        let lib = cairo().ok()?;
        // SAFETY: plain constructor; an error gives an inert object.
        let raw = unsafe { (lib.cairo_font_options_create)() };
        if raw.is_null() {
            return None;
        }
        let options = Self { raw };
        // SAFETY: the options are live.
        unsafe {
            (lib.cairo_font_options_set_antialias)(raw, CairoAntialias::CAIRO_ANTIALIAS_GRAY)
        };
        let style = match hint {
            HintStyle::None => CairoHintStyle::CAIRO_HINT_STYLE_NONE,
            HintStyle::Slight => CairoHintStyle::CAIRO_HINT_STYLE_SLIGHT,
            HintStyle::Medium => CairoHintStyle::CAIRO_HINT_STYLE_MEDIUM,
            HintStyle::Full => CairoHintStyle::CAIRO_HINT_STYLE_FULL,
        };
        // SAFETY: the options are live.
        unsafe { (lib.cairo_font_options_set_hint_style)(raw, style) };
        // SAFETY: the options are live.
        unsafe {
            (lib.cairo_font_options_set_hint_metrics)(raw, CairoHintMetrics::CAIRO_HINT_METRICS_OFF)
        };
        Some(options)
    }
}

impl Drop for FontOptions {
    fn drop(&mut self) {
        if let Ok(lib) = cairo() {
            // SAFETY: `self` owns the live options.
            unsafe { (lib.cairo_font_options_destroy)(self.raw) };
        }
    }
}

static FACE_KEY: CairoUserDataKey = CairoUserDataKey { unused: 0 };

callback! {
    /// # Safety
    ///
    /// Cairo passes the face pointer that `FontFace::from_ft_face` stored,
    /// one time.
    fn release_ft_face(data: *mut c_void)
        [boundary "cairo font face destroy", fallback ()]
    {
        // SAFETY: the user data owns one reference to the face.
        unsafe { super::freetype::release_face(data.cast()) }
    }
}

pub(crate) struct FontFace {
    raw: *mut CairoFontFaceRaw,
}

impl FontFace {
    pub(crate) fn from_ft_face(face: FtFace) -> Option<Self> {
        let lib = cairo().ok()?;
        // SAFETY: the face is live; Cairo keeps the pointer, and the user
        // data below keeps the face alive until Cairo frees the font face.
        let raw = unsafe { (lib.cairo_ft_font_face_create_for_ft_face)(face.as_raw(), 0) };
        let font = Self { raw };
        // SAFETY: Cairo constructors never return null.
        let status = unsafe { (lib.cairo_font_face_status)(raw) };
        if status != CairoStatus::CAIRO_STATUS_SUCCESS {
            return None;
        }
        let data = face.into_raw();
        // SAFETY: the font face is live; the key is a static, and the
        // callback releases the face reference that `data` now holds.
        let status = unsafe {
            (lib.cairo_font_face_set_user_data)(
                raw,
                &raw const FACE_KEY,
                data.cast(),
                Some(release_ft_face),
            )
        };
        if status != CairoStatus::CAIRO_STATUS_SUCCESS {
            drop(font);
            // SAFETY: Cairo did not take the reference, so it is released
            // here, after the font face that used it.
            unsafe { super::freetype::release_face(data) };
            return None;
        }
        Some(font)
    }
}

impl Drop for FontFace {
    fn drop(&mut self) {
        if let Ok(lib) = cairo() {
            // SAFETY: `self` owns one reference to the live font face.
            unsafe { (lib.cairo_font_face_destroy)(self.raw) };
        }
    }
}

pub(crate) type Matrix = [f64; 6];

pub(crate) struct Context<'s> {
    raw: *mut CairoRaw,
    lib: &'static Cairo,
    _target: PhantomData<&'s Surface<'s>>,
}

impl<'s> Context<'s> {
    pub(crate) fn new(target: &'s Surface<'_>) -> Result<Self, CairoFailure> {
        let lib = cairo()?;
        // SAFETY: the surface is live and outlives the context.
        let raw = unsafe { (lib.cairo_create)(target.raw) };
        let context = Self {
            raw,
            lib,
            _target: PhantomData,
        };
        if context.ok() {
            Ok(context)
        } else {
            Err(CairoFailure::Status)
        }
    }

    pub(crate) fn ok(&self) -> bool {
        // SAFETY: the context is live.
        let status = unsafe { (self.lib.cairo_status)(self.raw) };
        status == CairoStatus::CAIRO_STATUS_SUCCESS
    }

    pub(crate) fn save(&self) {
        // SAFETY: the context is live.
        unsafe { (self.lib.cairo_save)(self.raw) }
    }

    pub(crate) fn restore(&self) {
        // SAFETY: the context is live; the painter balances each save.
        unsafe { (self.lib.cairo_restore)(self.raw) }
    }

    pub(crate) fn push_group(&self) {
        // SAFETY: the context is live.
        unsafe { (self.lib.cairo_push_group)(self.raw) }
    }

    pub(crate) fn pop_group_with_alpha(&self, alpha: f64) {
        // SAFETY: the context is live, and a group is open.
        unsafe { (self.lib.cairo_pop_group_to_source)(self.raw) }
        // SAFETY: the context is live.
        unsafe { (self.lib.cairo_paint_with_alpha)(self.raw, alpha) }
    }

    pub(crate) fn scale(&self, x: f64, y: f64) {
        // SAFETY: the context is live.
        unsafe { (self.lib.cairo_scale)(self.raw, x, y) }
    }

    pub(crate) fn translate(&self, x: f64, y: f64) {
        // SAFETY: the context is live.
        unsafe { (self.lib.cairo_translate)(self.raw, x, y) }
    }

    pub(crate) fn transform(&self, [xx, yx, xy, yy, x0, y0]: Matrix) {
        let matrix = CairoMatrix {
            xx,
            yx,
            xy,
            yy,
            x0,
            y0,
        };
        // SAFETY: the context is live and the matrix is valid for the call.
        unsafe { (self.lib.cairo_transform)(self.raw, &raw const matrix) }
    }

    pub(crate) fn matrix(&self) -> Matrix {
        let mut matrix = CairoMatrix {
            xx: 1.0,
            yx: 0.0,
            xy: 0.0,
            yy: 1.0,
            x0: 0.0,
            y0: 0.0,
        };
        // SAFETY: the context is live and the out-pointer is valid.
        unsafe { (self.lib.cairo_get_matrix)(self.raw, &raw mut matrix) };
        [
            matrix.xx, matrix.yx, matrix.xy, matrix.yy, matrix.x0, matrix.y0,
        ]
    }

    pub(crate) fn identity_matrix(&self) {
        // SAFETY: the context is live.
        unsafe { (self.lib.cairo_identity_matrix)(self.raw) }
    }

    pub(crate) fn set_clear(&self, clear: bool) {
        let op = if clear {
            CairoOperator::CAIRO_OPERATOR_CLEAR
        } else {
            CairoOperator::CAIRO_OPERATOR_OVER
        };
        // SAFETY: the context is live.
        unsafe { (self.lib.cairo_set_operator)(self.raw, op) }
    }

    pub(crate) fn set_source_rgba(&self, [red, green, blue, alpha]: [f64; 4]) {
        // SAFETY: the context is live.
        unsafe { (self.lib.cairo_set_source_rgba)(self.raw, red, green, blue, alpha) }
    }

    pub(crate) fn set_source(&self, pattern: &Pattern) {
        // SAFETY: both are live; the context takes a reference.
        unsafe { (self.lib.cairo_set_source)(self.raw, pattern.raw) }
    }

    pub(crate) fn set_source_surface(&self, surface: &Surface<'static>, x: f64, y: f64) {
        // SAFETY: both are live; the context takes a reference.
        unsafe { (self.lib.cairo_set_source_surface)(self.raw, surface.raw, x, y) }
    }

    pub(crate) fn set_fill_rule(&self, rule: FillRule) {
        let rule = match rule {
            FillRule::NonZero => CairoFillRule::CAIRO_FILL_RULE_WINDING,
            FillRule::EvenOdd => CairoFillRule::CAIRO_FILL_RULE_EVEN_ODD,
        };
        // SAFETY: the context is live.
        unsafe { (self.lib.cairo_set_fill_rule)(self.raw, rule) }
    }

    pub(crate) fn set_stroke(&self, width: f64, cap: LineCap, join: LineJoin, dash: &[f64]) {
        let cap = match cap {
            LineCap::Butt => CairoLineCap::CAIRO_LINE_CAP_BUTT,
            LineCap::Round => CairoLineCap::CAIRO_LINE_CAP_ROUND,
            LineCap::Square => CairoLineCap::CAIRO_LINE_CAP_SQUARE,
        };
        let join = match join {
            LineJoin::Miter => CairoLineJoin::CAIRO_LINE_JOIN_MITER,
            LineJoin::Round => CairoLineJoin::CAIRO_LINE_JOIN_ROUND,
            LineJoin::Bevel => CairoLineJoin::CAIRO_LINE_JOIN_BEVEL,
        };
        // SAFETY: the context is live.
        unsafe { (self.lib.cairo_set_line_width)(self.raw, width) };
        // SAFETY: the context is live.
        unsafe { (self.lib.cairo_set_line_cap)(self.raw, cap) };
        // SAFETY: the context is live.
        unsafe { (self.lib.cairo_set_line_join)(self.raw, join) };
        // SAFETY: the context is live.
        unsafe { (self.lib.cairo_set_miter_limit)(self.raw, choscorui_core::MITER_LIMIT) };
        let count = CInt::try_from(dash.len()).unwrap_or(0);
        // SAFETY: the context is live and `dash` holds `count` values,
        // which Cairo copies.
        unsafe { (self.lib.cairo_set_dash)(self.raw, dash.as_ptr(), count, 0.0) };
    }

    pub(crate) fn new_path(&self) {
        // SAFETY: the context is live.
        unsafe { (self.lib.cairo_new_path)(self.raw) }
    }

    pub(crate) fn move_to(&self, x: f64, y: f64) {
        // SAFETY: the context is live.
        unsafe { (self.lib.cairo_move_to)(self.raw, x, y) }
    }

    pub(crate) fn line_to(&self, x: f64, y: f64) {
        // SAFETY: the context is live.
        unsafe { (self.lib.cairo_line_to)(self.raw, x, y) }
    }

    pub(crate) fn curve_to(&self, a: (f64, f64), b: (f64, f64), end: (f64, f64)) {
        // SAFETY: the context is live.
        unsafe { (self.lib.cairo_curve_to)(self.raw, a.0, a.1, b.0, b.1, end.0, end.1) }
    }

    pub(crate) fn close_path(&self) {
        // SAFETY: the context is live.
        unsafe { (self.lib.cairo_close_path)(self.raw) }
    }

    pub(crate) fn rectangle(&self, x: f64, y: f64, width: f64, height: f64) {
        // SAFETY: the context is live.
        unsafe { (self.lib.cairo_rectangle)(self.raw, x, y, width, height) }
    }

    pub(crate) fn fill(&self) {
        // SAFETY: the context is live.
        unsafe { (self.lib.cairo_fill)(self.raw) }
    }

    pub(crate) fn stroke(&self) {
        // SAFETY: the context is live.
        unsafe { (self.lib.cairo_stroke)(self.raw) }
    }

    pub(crate) fn clip(&self) {
        // SAFETY: the context is live.
        unsafe { (self.lib.cairo_clip)(self.raw) }
    }

    pub(crate) fn paint(&self) {
        // SAFETY: the context is live.
        unsafe { (self.lib.cairo_paint)(self.raw) }
    }

    pub(crate) fn show_glyphs(
        &self,
        face: &FontFace,
        size: f64,
        options: &FontOptions,
        glyphs: &[(u32, f64, f64)],
    ) {
        let glyphs: Vec<CairoGlyph> = glyphs
            .iter()
            .map(|&(index, x, y)| CairoGlyph {
                index: CUlong::from(index),
                x,
                y,
            })
            .collect();
        let Ok(count) = CInt::try_from(glyphs.len()) else {
            return;
        };
        // SAFETY: the context and the face are live; the context takes a
        // reference to the face.
        unsafe { (self.lib.cairo_set_font_face)(self.raw, face.raw) };
        // SAFETY: the context is live.
        unsafe { (self.lib.cairo_set_font_size)(self.raw, size) };
        // SAFETY: the context and the options are live; Cairo copies them.
        unsafe { (self.lib.cairo_set_font_options)(self.raw, options.raw) };
        // SAFETY: the context is live and `glyphs` holds `count` glyphs.
        unsafe { (self.lib.cairo_show_glyphs)(self.raw, glyphs.as_ptr(), count) };
    }
}

impl Drop for Context<'_> {
    fn drop(&mut self) {
        // SAFETY: `self` owns one reference to the live context.
        unsafe { (self.lib.cairo_destroy)(self.raw) }
    }
}
