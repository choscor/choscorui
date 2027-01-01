use super::clipboard::path_units;
use super::com::{Guid, HResult, Interface, Unknown, borrowed, created};
use super::macros::{constants, functions, interfaces, structs};
use super::system::wide;
use super::text_source::{ScriptSink, TextSource};
use std::ffi::c_void;
use std::ops::Range;
use std::path::Path;

functions! {
    link "dwrite" {
        fn DWriteCreateFactory(
            factoryType: u32,
            iid: *const Guid,
            factory: *mut *mut c_void,
        ) -> HResult;
    }
}

structs! {
    struct DWRITE_FONT_METRICS {
        designUnitsPerEm: u16,
        ascent: u16,
        descent: u16,
        lineGap: i16,
        capHeight: u16,
        xHeight: u16,
        underlinePosition: i16,
        underlineThickness: u16,
        strikethroughPosition: i16,
        strikethroughThickness: u16,
    }
    struct DWRITE_GLYPH_OFFSET {
        advanceOffset: f32,
        ascenderOffset: f32,
    }
    struct DWRITE_SCRIPT_ANALYSIS {
        script: u16,
        shapes: u32,
    }
    struct DWRITE_GLYPH_RUN {
        fontFace: *mut c_void,
        fontEmSize: f32,
        glyphCount: u32,
        glyphIndices: *const u16,
        glyphAdvances: *const f32,
        glyphOffsets: *const DWRITE_GLYPH_OFFSET,
        isSideways: i32,
        bidiLevel: u32,
    }
    struct DWRITE_COLOR_F {
        r: f32,
        g: f32,
        b: f32,
        a: f32,
    }
    struct DWRITE_COLOR_GLYPH_RUN {
        glyphRun: DWRITE_GLYPH_RUN,
        glyphRunDescription: *mut c_void,
        baselineOriginX: f32,
        baselineOriginY: f32,
        runColor: DWRITE_COLOR_F,
        paletteIndex: u16,
    }
}

constants! {
    DWRITE_FACTORY_TYPE_SHARED: u32 = 0;
    DWRITE_FONT_STRETCH_NORMAL: u32 = 5;
    DWRITE_FONT_STYLE_NORMAL: u32 = 0;
    DWRITE_FONT_STYLE_ITALIC: u32 = 2;
    DWRITE_INFORMATIONAL_STRING_POSTSCRIPT_NAME: u32 = 17;
    DWRITE_MEASURING_MODE_NATURAL: u32 = 0;
}

const NOT_ENOUGH_SPACE: HResult = HResult(0x8007_007A_u32 as i32);

interfaces! {
    interface IDWriteFactory: Unknown = "b859ee5a-d838-4b5b-a2e8-1adc7d93db48" {
        3 => fn GetSystemFontCollection(
            fontCollection: *mut *mut c_void,
            checkForUpdates: i32,
        ) -> HResult;
        7 => fn CreateFontFileReference(
            filePath: *const u16,
            lastWriteTime: *const c_void,
            fontFile: *mut *mut c_void,
        ) -> HResult;
        21 => fn CreateTextAnalyzer(textAnalyzer: *mut *mut c_void) -> HResult;
    }
    interface IDWriteFactory2: IDWriteFactory = "0439fc60-ca44-4994-8dee-3a9af7b732ec" {
        26 => fn GetSystemFontFallback(fontFallback: *mut *mut c_void) -> HResult;
        28 => fn TranslateColorGlyphRun(
            baselineOriginX: f32,
            baselineOriginY: f32,
            glyphRun: *const DWRITE_GLYPH_RUN,
            glyphRunDescription: *const c_void,
            measuringMode: u32,
            worldToDeviceTransform: *const c_void,
            colorPaletteIndex: u32,
            colorLayers: *mut *mut c_void,
        ) -> HResult;
    }
    interface IDWriteFontCollection: Unknown = "a84cee02-3eea-4eee-a827-87c1a02a0fcc" {
        3 => fn GetFontFamilyCount() -> u32;
        4 => fn GetFontFamily(index: u32, fontFamily: *mut *mut c_void) -> HResult;
        5 => fn FindFamilyName(
            familyName: *const u16,
            index: *mut u32,
            exists: *mut i32,
        ) -> HResult;
    }
    interface IDWriteFontFamily: Unknown = "da20d8ef-812a-4c43-9802-62ec4abd7add" {
        6 => fn GetFamilyNames(names: *mut *mut c_void) -> HResult;
        7 => fn GetFirstMatchingFont(
            weight: u32,
            stretch: u32,
            style: u32,
            matchingFont: *mut *mut c_void,
        ) -> HResult;
    }
    interface IDWriteLocalizedStrings: Unknown = "08256209-099a-4b34-b86d-c22b110e7771" {
        4 => fn FindLocaleName(
            localeName: *const u16,
            index: *mut u32,
            exists: *mut i32,
        ) -> HResult;
        7 => fn GetStringLength(index: u32, length: *mut u32) -> HResult;
        8 => fn GetString(index: u32, stringBuffer: *mut u16, size: u32) -> HResult;
    }
    interface IDWriteFont: Unknown = "acd16696-8c14-4f5d-877e-fe3fc1d32737" {
        3 => fn GetFontFamily(fontFamily: *mut *mut c_void) -> HResult;
        4 => fn GetWeight() -> u32;
        6 => fn GetStyle() -> u32;
        9 => fn GetInformationalStrings(
            informationalStringID: u32,
            informationalStrings: *mut *mut c_void,
            exists: *mut i32,
        ) -> HResult;
        10 => fn GetSimulations() -> u32;
        12 => fn HasCharacter(unicodeValue: u32, exists: *mut i32) -> HResult;
        13 => fn CreateFontFace(fontFace: *mut *mut c_void) -> HResult;
    }
    interface IDWriteFontFace: Unknown = "5f49804d-7024-4d43-bfa9-d25984f53849" {
        8 => fn GetMetrics(fontFaceMetrics: *mut DWRITE_FONT_METRICS);
    }
    interface IDWriteFontFace2: IDWriteFontFace = "d8b768ff-64bc-4e66-982b-ec8e87f693f7" {
        30 => fn IsColorFont() -> i32;
    }
    interface IDWriteFontFallback: Unknown = "efa008f9-f7a1-48bf-b05c-f224713cc0ff" {
        3 => fn MapCharacters(
            analysisSource: *mut c_void,
            textPosition: u32,
            textLength: u32,
            baseFontCollection: *mut c_void,
            baseFamilyName: *const u16,
            baseWeight: u32,
            baseStyle: u32,
            baseStretch: u32,
            mappedLength: *mut u32,
            mappedFont: *mut *mut c_void,
            scale: *mut f32,
        ) -> HResult;
    }
    interface IDWriteTextAnalyzer: Unknown = "b7e6163e-7f46-43b4-84b3-e4e6249c365d" {
        3 => fn AnalyzeScript(
            analysisSource: *mut c_void,
            textPosition: u32,
            textLength: u32,
            analysisSink: *mut c_void,
        ) -> HResult;
        7 => fn GetGlyphs(
            textString: *const u16,
            textLength: u32,
            fontFace: *mut c_void,
            isSideways: i32,
            isRightToLeft: i32,
            scriptAnalysis: *const DWRITE_SCRIPT_ANALYSIS,
            localeName: *const u16,
            numberSubstitution: *mut c_void,
            features: *const *const c_void,
            featureRangeLengths: *const u32,
            featureRanges: u32,
            maxGlyphCount: u32,
            clusterMap: *mut u16,
            textProps: *mut u16,
            glyphIndices: *mut u16,
            glyphProps: *mut u16,
            actualGlyphCount: *mut u32,
        ) -> HResult;
        8 => fn GetGlyphPlacements(
            textString: *const u16,
            clusterMap: *const u16,
            textProps: *mut u16,
            textLength: u32,
            glyphIndices: *const u16,
            glyphProps: *const u16,
            glyphCount: u32,
            fontFace: *mut c_void,
            fontEmSize: f32,
            isSideways: i32,
            isRightToLeft: i32,
            scriptAnalysis: *const DWRITE_SCRIPT_ANALYSIS,
            localeName: *const u16,
            features: *const *const c_void,
            featureRangeLengths: *const u32,
            featureRanges: u32,
            glyphAdvances: *mut f32,
            glyphOffsets: *mut DWRITE_GLYPH_OFFSET,
        ) -> HResult;
    }
    interface IDWriteFactory3: IDWriteFactory2 = "9a1b41c3-d3bb-466a-87fc-fe67556a3b65" {
        36 => fn CreateFontSetBuilder(fontSetBuilder: *mut *mut c_void) -> HResult;
        37 => fn CreateFontCollectionFromFontSet(
            fontSet: *mut c_void,
            fontCollection: *mut *mut c_void,
        ) -> HResult;
    }
    interface IDWriteFontSetBuilder: Unknown = "2f642afe-9c68-4f40-b8be-457401afcb3d" {
        6 => fn CreateFontSet(fontSet: *mut *mut c_void) -> HResult;
    }
    interface IDWriteFontSetBuilder1: IDWriteFontSetBuilder = "3ff7715f-3cdc-4dc6-9b72-ec5621dccafd" {
        7 => fn AddFontFile(fontFile: *mut c_void) -> HResult;
    }
    interface IDWriteColorGlyphRunEnumerator: Unknown = "d31fbe17-f157-41a2-8d24-cb779e0560e8" {
        3 => fn MoveNext(hasRun: *mut i32) -> HResult;
        4 => fn GetCurrentRun(colorGlyphRun: *mut *const DWRITE_COLOR_GLYPH_RUN) -> HResult;
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) struct Variant {
    pub(crate) weight: u32,
    pub(crate) italic: bool,
}

impl Variant {
    fn style(self) -> u32 {
        if self.italic {
            DWRITE_FONT_STYLE_ITALIC
        } else {
            DWRITE_FONT_STYLE_NORMAL
        }
    }
}

#[derive(Clone)]
pub(crate) struct Writer {
    factory: IDWriteFactory2,
    analyzer: IDWriteTextAnalyzer,
    fallback: IDWriteFontFallback,
}

pub(crate) struct ShapedRun {
    pub(crate) clusters: Vec<u16>,
    pub(crate) glyphs: Vec<u16>,
    pub(crate) advances: Vec<f32>,
    pub(crate) offsets: Vec<DWRITE_GLYPH_OFFSET>,
}

pub(crate) struct ShapeInput<'a> {
    pub(crate) text: &'a [u16],
    pub(crate) locale: &'a [u16],
    pub(crate) right_to_left: bool,
    pub(crate) size: f32,
}

impl Writer {
    pub(crate) fn new() -> Result<Self, HResult> {
        // SAFETY: the identifier and the result are valid for the call.
        let call = |factory: *mut *mut c_void| unsafe {
            DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED, &IDWriteFactory2::IID, factory)
        };
        // SAFETY: a successful call stores a new factory of the type of the
        // identifier.
        let factory: IDWriteFactory2 = unsafe { created(call) }?;
        // SAFETY: the result is valid storage.
        let call = |analyzer: *mut *mut c_void| unsafe { factory.CreateTextAnalyzer(analyzer) };
        // SAFETY: a successful call stores a new text analyzer.
        let analyzer = unsafe { created(call) }?;
        // SAFETY: the result is valid storage.
        let call = |fallback: *mut *mut c_void| unsafe { factory.GetSystemFontFallback(fallback) };
        // SAFETY: a successful call stores a new font fallback.
        let fallback = unsafe { created(call) }?;
        Ok(Self {
            factory,
            analyzer,
            fallback,
        })
    }

    pub(crate) fn fonts(&self) -> Option<Collection> {
        // SAFETY: the result is valid storage.
        let call = |collection: *mut *mut c_void| unsafe {
            self.factory.GetSystemFontCollection(collection, 0)
        };
        // SAFETY: a successful call stores a new font collection.
        unsafe { created(call) }.ok().map(Collection)
    }

    fn font_set_builder(
        &self,
        factory: &IDWriteFactory3,
    ) -> Result<IDWriteFontSetBuilder1, HResult> {
        // SAFETY: the result is valid storage.
        let call = |builder: *mut *mut c_void| unsafe { factory.CreateFontSetBuilder(builder) };
        // SAFETY: a successful call stores a new builder.
        let builder: IDWriteFontSetBuilder = unsafe { created(call) }?;
        builder.cast()
    }

    pub(crate) fn reads_font_files(&self) -> bool {
        self.factory
            .cast()
            .and_then(|factory| self.font_set_builder(&factory))
            .is_ok()
    }

    pub(crate) fn fonts_of_file(&self, path: &Path) -> Result<Collection, HResult> {
        let factory: IDWriteFactory3 = self.factory.cast()?;
        let builder = self.font_set_builder(&factory)?;
        let path = path_units(path);
        // SAFETY: the path ends with a zero, and no time means the current one.
        let call = |file: *mut *mut c_void| unsafe {
            factory.CreateFontFileReference(path.as_ptr(), std::ptr::null(), file)
        };
        // SAFETY: a successful call stores a new font file.
        let file: Unknown = unsafe { created(call) }?;
        // SAFETY: the file is live, and the builder keeps a reference.
        unsafe { builder.AddFontFile(file.as_raw()) }.ok()?;
        // SAFETY: the result is valid storage.
        let call = |set: *mut *mut c_void| unsafe { builder.CreateFontSet(set) };
        // SAFETY: a successful call stores a new font set.
        let set: Unknown = unsafe { created(call) }?;
        // SAFETY: the set is live, and the result is valid storage.
        let call = |fonts: *mut *mut c_void| unsafe {
            factory.CreateFontCollectionFromFontSet(set.as_raw(), fonts)
        };
        // SAFETY: a successful call stores a new font collection.
        unsafe { created(call) }.map(Collection)
    }

    pub(crate) fn fallback_font(
        &self,
        text: &[u16],
        locale: &[u16],
        family: &str,
        variant: Variant,
    ) -> Option<Font> {
        let source = TextSource::new(text, locale, false);
        let family = wide(family);
        let (mut mapped, mut scale) = (0, 0.0);
        // SAFETY: the source and its text outlive the call, and the
        // family name ends with a zero.
        let call = |font: *mut *mut c_void| unsafe {
            self.fallback.MapCharacters(
                source.as_raw(),
                0,
                text.len() as u32,
                std::ptr::null_mut(),
                family.as_ptr(),
                variant.weight,
                variant.style(),
                DWRITE_FONT_STRETCH_NORMAL,
                &raw mut mapped,
                font,
                &raw mut scale,
            )
        };
        // SAFETY: a successful call stores null or a new font.
        unsafe { created(call) }.ok().map(Font)
    }

    pub(crate) fn scripts(
        &self,
        text: &[u16],
        locale: &[u16],
        right_to_left: bool,
    ) -> Option<Vec<(Range<usize>, DWRITE_SCRIPT_ANALYSIS)>> {
        let source = TextSource::new(text, locale, right_to_left);
        let sink = ScriptSink::new();
        // SAFETY: the source, its text, and the sink outlive the call.
        unsafe {
            self.analyzer
                .AnalyzeScript(source.as_raw(), 0, text.len() as u32, sink.as_raw())
        }
        .ok()
        .ok()?;
        Some(sink.into_runs())
    }

    pub(crate) fn shape(
        &self,
        face: &FontFace,
        input: &ShapeInput<'_>,
        script: &DWRITE_SCRIPT_ANALYSIS,
    ) -> Option<ShapedRun> {
        let length = input.text.len();
        let right_to_left = i32::from(input.right_to_left);
        let mut clusters = vec![0_u16; length];
        let mut text_properties = vec![0_u16; length];
        let mut capacity = length * 3 / 2 + 16;
        let (glyphs, glyph_properties) = loop {
            let mut glyphs = vec![0_u16; capacity];
            let mut properties = vec![0_u16; capacity];
            let mut count = 0;
            // SAFETY: the text, the map, and its properties have the stated
            // length, the glyph arrays have the stated capacity, and the
            // locale ends with a zero.
            let status = unsafe {
                self.analyzer.GetGlyphs(
                    input.text.as_ptr(),
                    length as u32,
                    face.0.as_raw(),
                    0,
                    right_to_left,
                    script,
                    input.locale.as_ptr(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                    std::ptr::null(),
                    0,
                    capacity as u32,
                    clusters.as_mut_ptr(),
                    text_properties.as_mut_ptr(),
                    glyphs.as_mut_ptr(),
                    properties.as_mut_ptr(),
                    &raw mut count,
                )
            };
            if status == NOT_ENOUGH_SPACE && capacity < usize::from(u16::MAX) {
                capacity *= 2;
                continue;
            }
            status.ok().ok()?;
            glyphs.truncate(count as usize);
            properties.truncate(count as usize);
            break (glyphs, properties);
        };
        let mut advances = vec![0.0; glyphs.len()];
        let mut offsets = vec![DWRITE_GLYPH_OFFSET::default(); glyphs.len()];
        // SAFETY: each array has the stated length, and the values come from
        // the call above.
        unsafe {
            self.analyzer.GetGlyphPlacements(
                input.text.as_ptr(),
                clusters.as_ptr(),
                text_properties.as_mut_ptr(),
                length as u32,
                glyphs.as_ptr(),
                glyph_properties.as_ptr(),
                glyphs.len() as u32,
                face.0.as_raw(),
                input.size,
                0,
                right_to_left,
                script,
                input.locale.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                0,
                advances.as_mut_ptr(),
                offsets.as_mut_ptr(),
            )
        }
        .ok()
        .ok()?;
        Some(ShapedRun {
            clusters,
            glyphs,
            advances,
            offsets,
        })
    }

    pub(super) fn color_layers(
        &self,
        run: &DWRITE_GLYPH_RUN,
        (x, y): (f32, f32),
        mut draw: impl FnMut(&DWRITE_COLOR_GLYPH_RUN),
    ) -> bool {
        // SAFETY: the run and its arrays are valid for the call.
        let call = |layers: *mut *mut c_void| unsafe {
            self.factory.TranslateColorGlyphRun(
                x,
                y,
                run,
                std::ptr::null(),
                DWRITE_MEASURING_MODE_NATURAL,
                std::ptr::null(),
                0,
                layers,
            )
        };
        // SAFETY: a successful call stores a new enumerator.
        let layers: Result<IDWriteColorGlyphRunEnumerator, HResult> = unsafe { created(call) };
        let Ok(layers) = layers else {
            return false;
        };
        loop {
            let mut more = 0;
            // SAFETY: the result is valid storage.
            let status = unsafe { layers.MoveNext(&raw mut more) };
            if status.ok().is_err() || more == 0 {
                return true;
            }
            let mut layer = std::ptr::null();
            // SAFETY: the result is valid storage.
            let status = unsafe { layers.GetCurrentRun(&raw mut layer) };
            // SAFETY: the run is null or lives until the next step of the
            // enumerator.
            let layer = unsafe { layer.as_ref() };
            if let (Ok(()), Some(layer)) = (status.ok(), layer) {
                draw(layer);
            }
        }
    }
}

pub(crate) struct Collection(IDWriteFontCollection);

impl Collection {
    pub(crate) fn font(&self, family: &str, variant: Variant) -> Option<Font> {
        let name = wide(family);
        let (mut index, mut exists) = (0, 0);
        // SAFETY: the name ends with a zero, and the results are storage.
        unsafe {
            self.0
                .FindFamilyName(name.as_ptr(), &raw mut index, &raw mut exists)
        }
        .ok()
        .ok()?;
        if exists == 0 {
            return None;
        }
        let family = self.family(index)?;
        // SAFETY: the result is valid storage.
        let call = |font: *mut *mut c_void| unsafe {
            family.GetFirstMatchingFont(
                variant.weight,
                DWRITE_FONT_STRETCH_NORMAL,
                variant.style(),
                font,
            )
        };
        // SAFETY: a successful call stores a new font.
        unsafe { created(call) }.ok().map(Font)
    }

    pub(crate) fn families(&self) -> Vec<String> {
        // SAFETY: the call has no conditions.
        let count = unsafe { self.0.GetFontFamilyCount() };
        (0..count)
            .filter_map(|index| family_name(&self.family(index)?))
            .collect()
    }

    fn family(&self, index: u32) -> Option<IDWriteFontFamily> {
        // SAFETY: the result is valid storage.
        let call = |family: *mut *mut c_void| unsafe { self.0.GetFontFamily(index, family) };
        // SAFETY: a successful call stores a new font family.
        unsafe { created(call) }.ok()
    }
}

fn family_name(family: &IDWriteFontFamily) -> Option<String> {
    // SAFETY: the result is valid storage.
    let call = |names: *mut *mut c_void| unsafe { family.GetFamilyNames(names) };
    // SAFETY: a successful call stores new strings.
    let names = unsafe { created(call) }.ok()?;
    english(&names)
}

fn english(strings: &IDWriteLocalizedStrings) -> Option<String> {
    let locale = wide("en-us");
    let (mut index, mut exists) = (0, 0);
    // SAFETY: the locale ends with a zero, and the results are storage.
    let found = unsafe { strings.FindLocaleName(locale.as_ptr(), &raw mut index, &raw mut exists) };
    if found.ok().is_err() || exists == 0 {
        index = 0;
    }
    let mut length = 0;
    // SAFETY: the result is valid storage.
    unsafe { strings.GetStringLength(index, &raw mut length) }
        .ok()
        .ok()?;
    let mut buffer = vec![0_u16; length as usize + 1];
    // SAFETY: the buffer has the stated size.
    unsafe { strings.GetString(index, buffer.as_mut_ptr(), length + 1) }
        .ok()
        .ok()?;
    buffer.pop();
    String::from_utf16(&buffer).ok()
}

pub(crate) struct Font(IDWriteFont);

impl Font {
    pub(crate) fn family(&self) -> Option<String> {
        // SAFETY: the result is valid storage.
        let call = |family: *mut *mut c_void| unsafe { self.0.GetFontFamily(family) };
        // SAFETY: a successful call stores a new font family.
        let family = unsafe { created(call) }.ok()?;
        family_name(&family)
    }

    pub(crate) fn variant(&self) -> Variant {
        Variant {
            // SAFETY: the call has no conditions.
            weight: unsafe { self.0.GetWeight() },
            // SAFETY: as above.
            italic: unsafe { self.0.GetStyle() } != DWRITE_FONT_STYLE_NORMAL,
        }
    }

    pub(crate) fn simulations(&self) -> u32 {
        // SAFETY: the call has no conditions.
        unsafe { self.0.GetSimulations() }
    }

    pub(crate) fn postscript_name(&self) -> Option<String> {
        let mut exists = 0;
        // SAFETY: the results are valid storage.
        let call = |strings: *mut *mut c_void| unsafe {
            self.0.GetInformationalStrings(
                DWRITE_INFORMATIONAL_STRING_POSTSCRIPT_NAME,
                strings,
                &raw mut exists,
            )
        };
        // SAFETY: a successful call stores null or new strings.
        let strings = unsafe { created(call) }.ok()?;
        english(&strings)
    }

    pub(crate) fn has_character(&self, character: char) -> bool {
        let mut exists = 0;
        // SAFETY: the result is valid storage.
        let status = unsafe { self.0.HasCharacter(u32::from(character), &raw mut exists) };
        status.ok().is_ok() && exists != 0
    }

    pub(crate) fn face(&self) -> Option<FontFace> {
        // SAFETY: the result is valid storage.
        let call = |face: *mut *mut c_void| unsafe { self.0.CreateFontFace(face) };
        // SAFETY: a successful call stores a new font face.
        unsafe { created(call) }.ok().map(FontFace)
    }
}

#[derive(Clone)]
pub(crate) struct FontFace(IDWriteFontFace);

impl FontFace {
    pub(crate) fn metrics(&self) -> DWRITE_FONT_METRICS {
        let mut metrics = DWRITE_FONT_METRICS::default();
        // SAFETY: the result is valid storage.
        unsafe { self.0.GetMetrics(&raw mut metrics) };
        metrics
    }

    pub(crate) fn has_color(&self) -> bool {
        self.0.cast::<IDWriteFontFace2>().is_ok_and(|face| {
            // SAFETY: the call has no conditions.
            unsafe { face.IsColorFont() != 0 }
        })
    }

    pub(super) fn raw(&self) -> *mut c_void {
        self.0.as_raw()
    }
}

pub(super) fn run_face(run: &DWRITE_GLYPH_RUN) -> Option<FontFace> {
    // SAFETY: a run that DirectWrite made holds a live font face.
    unsafe { borrowed(run.fontFace) }.map(FontFace)
}
