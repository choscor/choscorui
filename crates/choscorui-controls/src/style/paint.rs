use super::{
    ControlKind, Corners, Cursor, Orientation, ResolvedStyle, Ring, Slot, StyleQuery, Styles,
    Transitions, VisualState,
};
use choscorui_core::grapheme_boundaries;
use choscorui_core::{
    Color, DesignTokens, DisplayList, FillRule, Icon, KeyConvention, Localizer, Paint, Path, Point,
    Rect, Shadow, Size, StrokeStyle, TextRun, TextShaper, TextStyle, TypeSpec,
};
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

pub trait TextMeasure {
    fn width(&self, text: &str, spec: &TypeSpec) -> f64;

    fn run_width(&self, text: &str, run: &TextRun<'_>) -> f64 {
        estimate(text, run.size, run.tracking)
    }
}

fn estimate(text: &str, size: f64, tracking: f64) -> f64 {
    let count = choscorui_core::grapheme_boundaries(text)
        .len()
        .saturating_sub(1) as f64;
    count * (size * 0.55 + tracking)
}

fn spec_run(spec: &TypeSpec) -> TextRun<'static> {
    TextRun {
        family: spec.family.name(),
        size: spec.size,
        weight: spec.weight,
        slant: spec.slant,
        tracking: spec.tracking,
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct EstimatedText;

impl TextMeasure for EstimatedText {
    fn width(&self, text: &str, spec: &TypeSpec) -> f64 {
        estimate(text, spec.size, spec.tracking)
    }
}

pub struct ShapedText<'a> {
    shaper: &'a dyn TextShaper,
    widths: RefCell<HashMap<(String, u64, u16, u64), f64>>,
}

impl<'a> ShapedText<'a> {
    pub fn new(shaper: &'a dyn TextShaper) -> Self {
        Self {
            shaper,
            widths: RefCell::new(HashMap::new()),
        }
    }
}

impl TextMeasure for ShapedText<'_> {
    fn width(&self, text: &str, spec: &TypeSpec) -> f64 {
        self.run_width(text, &spec_run(spec))
    }

    fn run_width(&self, text: &str, run: &TextRun<'_>) -> f64 {
        if text.is_empty() {
            return 0.0;
        }
        let slant = u16::from(run.slant == choscorui_core::FontSlant::Italic) << 15;
        let key = (
            format!("{}\u{0}{text}", run.family),
            run.size.to_bits(),
            run.weight.0 | slant,
            run.tracking.to_bits(),
        );
        if let Some(width) = self.widths.borrow().get(&key) {
            return *width;
        }
        let style = TextStyle::new(run.family, run.size)
            .with_weight(run.weight)
            .with_slant(run.slant)
            .with_tracking(run.tracking);
        let width = self.shaper.shape(text, &style, None).map_or_else(
            |_| estimate(text, run.size, run.tracking),
            |layout| layout.size().width,
        );
        let mut widths = self.widths.borrow_mut();
        if widths.len() > 4096 {
            widths.clear();
        }
        widths.insert(key, width);
        width
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TextAlign {
    #[default]
    Start,
    Center,
    End,
}

fn rounded_path(rect: Rect, corners: &Corners, rtl: bool) -> Path {
    Path::rounded_rect_corners(rect, corners.physical(rtl))
}

pub fn paint_in(paint: &Paint, rect: Rect, rtl: bool) -> Paint {
    let place = |point: Point| {
        let x = if rtl {
            rect.max_x() - point.x * rect.size.width
        } else {
            rect.origin.x + point.x * rect.size.width
        };
        Point::new(x, rect.origin.y + point.y * rect.size.height)
    };
    match paint {
        Paint::Solid(_) => paint.clone(),
        Paint::LinearGradient { start, end, stops } => Paint::LinearGradient {
            start: place(*start),
            end: place(*end),
            stops: stops.clone(),
        },
        Paint::RadialGradient {
            center,
            radius,
            stops,
        } => Paint::RadialGradient {
            center: place(*center),
            radius: radius * rect.size.width.max(rect.size.height),
            stops: stops.clone(),
        },
    }
}

pub fn fill_shape(list: &mut DisplayList, rect: Rect, corners: &Corners, rtl: bool, paint: &Paint) {
    if paint.is_transparent() || rect.size.width <= 0.0 || rect.size.height <= 0.0 {
        return;
    }
    let square = corners.is_uniform() && corners.top_start <= 0.0;
    match paint.solid_color() {
        Some(color) if square => list.fill_rect(rect, color),
        Some(color) if corners.is_uniform() => {
            let _ = list.fill_rounded_rect(rect, corners.top_start, color);
        }
        _ => {
            let path = if square {
                Path::rect(rect)
            } else {
                rounded_path(rect, corners, rtl)
            };
            let _ = list.fill_path(path, paint_in(paint, rect, rtl), FillRule::NonZero);
        }
    }
}

pub fn fill_area(list: &mut DisplayList, rect: Rect, rtl: bool, paint: &Paint) {
    match paint.solid_color() {
        Some(color) => list.fill_rect(rect, color),
        None => fill_shape(list, rect, &Corners::ZERO, rtl, paint),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FramedRing {
    pub rect: Rect,
    pub radii: [f64; 4],
    pub ring: Ring,
}

impl FramedRing {
    pub fn paint(&self, list: &mut DisplayList) {
        let [first, ..] = self.radii;
        let (width, color) = (self.ring.width, self.ring.color);
        if self.radii.iter().all(|radius| *radius == first) {
            let _ = list.draw_ring(self.rect, first, width, color);
        } else {
            let half = width / 2.0;
            let grown = self
                .radii
                .map(|radius| if radius > 0.0 { radius + half } else { 0.0 });
            let path = Path::rounded_rect_corners(self.rect.inset(-half), grown);
            let _ = list.stroke_path(path, Paint::Solid(color), StrokeStyle::new(width));
        }
    }
}

pub fn paint_box(list: &mut DisplayList, rect: Rect, style: &ResolvedStyle, rtl: bool) {
    let radii = clamp_corners(style.radius).physical(rtl);
    let uniform = style.radius.is_uniform();
    let shadow = |list: &mut DisplayList, shadow: &Shadow| {
        let _ = if uniform {
            list.draw_shadow(rect, radii[0], *shadow)
        } else {
            list.draw_shadow_corners(rect, radii, *shadow)
        };
    };
    for layer in style.shadow.iter().filter(|layer| !layer.inset) {
        shadow(list, layer);
    }
    if let Some(ring) = style.ring
        && ring.width > 0.0
        && ring.color.alpha > 0
    {
        if uniform {
            let _ = list.draw_ring(rect, radii[0], ring.width, ring.color);
        } else {
            let half = ring.width / 2.0;
            let grown = grow(style.radius, half);
            let _ = list.stroke_path(
                rounded_path(rect.inset(-half), &grown, rtl),
                Paint::Solid(ring.color),
                StrokeStyle::new(ring.width),
            );
        }
    }
    if style.backdrop_blur > 0.0 {
        let _ = if uniform {
            list.backdrop_blur(rect, radii[0], style.backdrop_blur)
        } else {
            list.backdrop_blur_corners(rect, radii, style.backdrop_blur)
        };
    }
    fill_shape(list, rect, &style.radius, rtl, &style.background);
    for layer in style.shadow.iter().filter(|layer| layer.inset) {
        shadow(list, layer);
    }
    if style.has_border() {
        paint_border(list, rect, style, rtl);
    }
}

fn clamp_corners(corners: Corners) -> Corners {
    Corners {
        top_start: corners.top_start.max(0.0),
        top_end: corners.top_end.max(0.0),
        bottom_end: corners.bottom_end.max(0.0),
        bottom_start: corners.bottom_start.max(0.0),
    }
}

fn grow(corners: Corners, by: f64) -> Corners {
    let g = |r: f64| if r > 0.0 { r + by } else { 0.0 };
    Corners {
        top_start: g(corners.top_start),
        top_end: g(corners.top_end),
        bottom_end: g(corners.bottom_end),
        bottom_start: g(corners.bottom_start),
    }
}

fn paint_border(list: &mut DisplayList, rect: Rect, style: &ResolvedStyle, rtl: bool) {
    let width = style.border_width;
    let half = width / 2.0;
    if style.border_sides.is_all() {
        let inner = rect.inset(half);
        let corners = grow(style.radius, -half);
        if corners.is_uniform() {
            let _ =
                list.stroke_rounded_rect(inner, corners.top_start.max(0.0), style.border, width);
        } else {
            let _ = list.stroke_path(
                rounded_path(inner, &corners, rtl),
                Paint::Solid(style.border),
                StrokeStyle::new(width),
            );
        }
        return;
    }
    let sides = style.border_sides;
    let (left, right) = if rtl {
        (sides.inline_end, sides.inline_start)
    } else {
        (sides.inline_start, sides.inline_end)
    };
    let (x, y, w, h) = (
        rect.origin.x,
        rect.origin.y,
        rect.size.width,
        rect.size.height,
    );
    if sides.block_start {
        list.fill_rect(Rect::from_xywh(x, y, w, width), style.border);
    }
    if sides.block_end {
        list.fill_rect(Rect::from_xywh(x, y + h - width, w, width), style.border);
    }
    if left {
        list.fill_rect(Rect::from_xywh(x, y, width, h), style.border);
    }
    if right {
        list.fill_rect(Rect::from_xywh(x + w - width, y, width, h), style.border);
    }
}

pub fn paint_slot(
    list: &mut DisplayList,
    rect: Rect,
    style: &ResolvedStyle,
    rtl: bool,
    content: impl FnOnce(&mut DisplayList, Rect),
) {
    let rect = rect.translate(0.0, style.offset_y);
    let faded = style.opacity < 1.0;
    if faded {
        let _ = list.push_opacity(style.opacity.clamp(0.0, 1.0));
    }
    paint_box(list, rect, style, rtl);
    content(list, content_rect(rect, style, rtl));
    if faded {
        let _ = list.pop_opacity();
    }
}

pub fn content_rect(rect: Rect, style: &ResolvedStyle, rtl: bool) -> Rect {
    let (left, right) = style.padding.left_right(rtl);
    Rect::new(
        Point::new(
            rect.origin.x + left,
            rect.origin.y + style.padding.block_start,
        ),
        Size::new(
            (rect.size.width - left - right).max(0.0),
            (rect.size.height - style.padding.vertical()).max(0.0),
        ),
    )
}

pub fn align_x(rect: Rect, width: f64, align: TextAlign, rtl: bool) -> f64 {
    let start = match (align, rtl) {
        (TextAlign::Center, _) => return rect.origin.x + (rect.size.width - width) / 2.0,
        (TextAlign::Start, false) | (TextAlign::End, true) => true,
        _ => false,
    };
    if start {
        rect.origin.x
    } else {
        rect.max_x() - width
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TextOverflow {
    #[default]
    Ellipsis,
    Clip,
}

#[derive(Clone, Copy, Debug)]
pub struct TextLine<'a> {
    pub text: &'a str,
    pub spec: TypeSpec,
    pub color: Color,
    pub align: TextAlign,
    pub rtl: bool,
    pub underline: bool,
    pub mark: Option<usize>,
    pub overflow: TextOverflow,
}

impl<'a> TextLine<'a> {
    pub fn new(text: &'a str, style: &ResolvedStyle, rtl: bool) -> Self {
        Self {
            text,
            spec: style.text,
            color: style.foreground,
            align: TextAlign::Start,
            rtl,
            underline: style.underline,
            mark: None,
            overflow: TextOverflow::Ellipsis,
        }
    }

    #[must_use]
    pub fn mark(mut self, mark: Option<usize>) -> Self {
        self.mark = mark;
        self
    }

    #[must_use]
    pub fn overflow(mut self, overflow: TextOverflow) -> Self {
        self.overflow = overflow;
        self
    }

    #[must_use]
    pub fn align(mut self, align: TextAlign) -> Self {
        self.align = align;
        self
    }

    #[must_use]
    pub fn color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }
}

pub const ELLIPSIS: &str = "\u{2026}";

const FIT_TOLERANCE: f64 = 0.01;

pub fn truncate_end<'a>(
    text: &'a str,
    spec: &TypeSpec,
    width: f64,
    measure: &dyn TextMeasure,
) -> (Cow<'a, str>, f64) {
    let full = measure.width(text, spec);
    if full <= width + FIT_TOLERANCE {
        return (Cow::Borrowed(text), full);
    }
    let boundaries = grapheme_boundaries(text);
    let candidate = |count: usize| -> String {
        let end = boundaries[count.min(boundaries.len() - 1)];
        format!("{}{ELLIPSIS}", text[..end].trim_end())
    };
    let (mut low, mut high) = (0, boundaries.len().saturating_sub(1));
    while low < high {
        let mid = (low + high).div_ceil(2);
        if measure.width(&candidate(mid), spec) <= width + FIT_TOLERANCE {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    let cut = candidate(low);
    let cut_width = measure.width(&cut, spec);
    (Cow::Owned(cut), cut_width)
}

pub fn draw_text(
    list: &mut DisplayList,
    rect: Rect,
    line: &TextLine<'_>,
    measure: &dyn TextMeasure,
) -> Rect {
    let spec = &line.spec;
    if line.text.is_empty() || line.color.alpha == 0 {
        return Rect::new(rect.origin, Size::new(0.0, 0.0));
    }
    let room = rect.size.width.max(0.0);
    let (text, width) = match line.overflow {
        TextOverflow::Ellipsis => truncate_end(line.text, spec, room, measure),
        TextOverflow::Clip => (Cow::Borrowed(line.text), measure.width(line.text, spec)),
    };
    let x = align_x(rect, width, line.align, line.rtl);
    let top = rect.origin.y + (rect.size.height - spec.line_height) / 2.0;
    let clip = width > room + FIT_TOLERANCE;
    if clip {
        list.push_clip(Rect::from_xywh(rect.origin.x, top, room, spec.line_height));
    }
    let run = spec_run(spec);
    let baseline = top + spec.baseline();
    let _ = list.draw_text_run(Point::new(x, baseline), &text, &run, line.color);
    if line.underline {
        let y = baseline + (spec.size * 0.12).max(1.0);
        list.fill_rect(Rect::from_xywh(x, y, width, 1.0), line.color);
    }
    let mark = line.mark.filter(|_| matches!(text, Cow::Borrowed(_)));
    if let Some(start) = mark.filter(|start| text.is_char_boundary(*start))
        && let Some(ch) = text[start..].chars().next()
    {
        let offset = measure.width(&text[..start], spec);
        let mark_width = measure.width(&text[start..start + ch.len_utf8()], spec);
        let y = baseline + (spec.size * 0.12).max(1.0);
        list.fill_rect(Rect::from_xywh(x + offset, y, mark_width, 1.0), line.color);
    }
    if clip {
        let _ = list.pop_clip();
        return Rect::from_xywh(rect.origin.x, top, room, spec.line_height);
    }
    Rect::from_xywh(x, top, width, spec.line_height)
}

pub fn draw_icon(list: &mut DisplayList, rect: Rect, icon: Icon, size: f64, color: Color) {
    if size <= 0.0 || color.alpha == 0 {
        return;
    }
    let center = rect.center();
    let _ = icon.draw(
        list,
        Rect::from_xywh(center.x - size / 2.0, center.y - size / 2.0, size, size),
        color,
    );
}

pub struct PaintContext<'a> {
    pub list: &'a mut DisplayList,
    pub bounds: Rect,
    pub tokens: &'a DesignTokens,
    pub styles: &'a Styles,
    pub text: &'a dyn TextMeasure,
    pub rtl: bool,
    pub state: VisualState,
    pub time: f64,
    pub strings: &'a Localizer,
    pub key_convention: KeyConvention,
    key: u64,
    transitions: Option<&'a Transitions>,
    pointer: Option<(Point, &'a Cell<Cursor>)>,
    dimmed: bool,
    framed: Option<&'a Cell<Option<FramedRing>>>,
}

impl<'a> PaintContext<'a> {
    pub fn new(
        list: &'a mut DisplayList,
        bounds: Rect,
        tokens: &'a DesignTokens,
        styles: &'a Styles,
        text: &'a dyn TextMeasure,
    ) -> Self {
        Self {
            list,
            bounds,
            tokens,
            styles,
            text,
            rtl: false,
            state: VisualState::NONE,
            time: 0.0,
            strings: Localizer::builtin(),
            key_convention: KeyConvention::Mac,
            key: tokens.fingerprint(),
            transitions: None,
            pointer: None,
            dimmed: false,
            framed: None,
        }
    }

    #[must_use]
    pub fn rtl(mut self, rtl: bool) -> Self {
        self.rtl = rtl;
        self
    }

    #[must_use]
    pub fn state(mut self, state: VisualState) -> Self {
        self.state = state;
        self
    }

    #[must_use]
    pub fn time(mut self, time: f64) -> Self {
        self.time = time;
        self
    }

    #[must_use]
    pub fn strings(mut self, strings: &'a Localizer) -> Self {
        self.strings = strings;
        self
    }

    #[must_use]
    pub fn key_convention(mut self, key_convention: KeyConvention) -> Self {
        self.key_convention = key_convention;
        self
    }

    #[must_use]
    pub(crate) fn transitions(mut self, transitions: &'a Transitions) -> Self {
        self.transitions = Some(transitions);
        self
    }

    pub fn at(&mut self, bounds: Rect) -> PaintContext<'_> {
        PaintContext {
            list: self.list,
            bounds,
            tokens: self.tokens,
            styles: self.styles,
            text: self.text,
            rtl: self.rtl,
            state: self.state,
            time: self.time,
            strings: self.strings,
            key_convention: self.key_convention,
            key: self.key,
            transitions: self.transitions,
            pointer: self.pointer,
            dimmed: self.dimmed,
            framed: self.framed,
        }
    }

    #[must_use]
    pub(crate) fn framed(mut self, sink: &'a Cell<Option<FramedRing>>) -> Self {
        self.framed = Some(sink);
        self
    }

    fn leave_ring(&mut self, rect: Rect, radii: [f64; 4], ring: Ring) -> bool {
        let Some(sink) = self.framed else {
            return false;
        };
        if sink.get().is_none() {
            sink.set(Some(FramedRing { rect, radii, ring }));
        }
        true
    }

    pub fn paint_box(&mut self, rect: Rect, style: &ResolvedStyle) {
        let ring = style
            .ring
            .filter(|ring| ring.width > 0.0 && ring.color.alpha > 0);
        let radii = clamp_corners(style.radius).physical(self.rtl);
        match ring {
            Some(ring) if self.leave_ring(rect, radii, ring) => {
                let plain = ResolvedStyle {
                    ring: None,
                    ..style.clone()
                };
                paint_box(self.list, rect, &plain, self.rtl);
            }
            _ => paint_box(self.list, rect, style, self.rtl),
        }
    }

    pub fn ring_around(&mut self, rect: Rect, radius: f64, ring: Ring) {
        if !self.leave_ring(rect, [radius; 4], ring) {
            let _ = self.list.draw_ring(rect, radius, ring.width, ring.color);
        }
    }

    #[must_use]
    pub(crate) fn pointer(mut self, point: Point, sink: &'a Cell<Cursor>) -> Self {
        self.pointer = Some((point, sink));
        self
    }

    #[must_use]
    pub(crate) fn dimmed(mut self, dimmed: bool) -> Self {
        self.dimmed = dimmed;
        self
    }

    pub fn cursor(&self, rect: Rect, cursor: Cursor) {
        if let Some((point, sink)) = self.pointer
            && cursor != Cursor::Auto
            && rect.contains(point)
        {
            sink.set(cursor);
        }
    }

    pub fn style(&self, query: StyleQuery) -> ResolvedStyle {
        let target = self.styles.resolve_keyed(self.key, self.tokens, query);
        let mut style = match self.transitions {
            Some(transitions) => transitions.apply(&query, target, self.tokens, |earlier| {
                self.styles.resolve_keyed(self.key, self.tokens, earlier)
            }),
            None => target,
        };
        if self.dimmed && query.state.disabled() {
            style.opacity = 1.0;
        }
        style
    }

    pub fn edge_panel(&mut self, rect: Rect, style: &ResolvedStyle, mirror: bool) {
        let rtl = std::mem::replace(&mut self.rtl, mirror);
        self.slot(rect, style, |_, _| {});
        self.rtl = rtl;
    }

    pub fn slot(
        &mut self,
        rect: Rect,
        style: &ResolvedStyle,
        content: impl FnOnce(&mut PaintContext<'_>, Rect),
    ) {
        let rect = rect.translate(0.0, style.offset_y);
        let faded = style.opacity < 1.0;
        if faded {
            let _ = self.list.push_opacity(style.opacity.clamp(0.0, 1.0));
        }
        self.paint_box(rect, style);
        self.cursor(rect, style.cursor);
        let inner = content_rect(rect, style, self.rtl);
        content(&mut self.at(inner), inner);
        if faded {
            let _ = self.list.pop_opacity();
        }
    }

    pub fn focus_ring(&mut self, rect: Rect, radius: f64) {
        if !self.state.focus_visible() {
            return;
        }
        let query =
            StyleQuery::new(ControlKind::Button, Slot::Root).state(VisualState::FOCUS_VISIBLE);
        let mut style = self.style(query);
        style.radius = Corners::all(radius);
        self.ring_inside(rect, &style);
    }

    pub fn ring_inside(&mut self, rect: Rect, style: &ResolvedStyle) {
        if let Some(ring) = style.ring.filter(|ring| ring.width > 0.0) {
            let radius = style.radius.top_start;
            self.ring_around(rect.inset(ring.width), radius, ring);
        }
    }

    pub fn label(
        &mut self,
        rect: Rect,
        text: &str,
        style: &ResolvedStyle,
        align: TextAlign,
    ) -> Rect {
        let line = TextLine::new(text, style, self.rtl).align(align);
        draw_text(self.list, rect, &line, self.text)
    }

    pub(crate) fn label_and_trailing(
        &mut self,
        rect: Rect,
        text: &str,
        style: &ResolvedStyle,
        trailing: &str,
        trailing_style: &ResolvedStyle,
    ) {
        let drawn = self.label(rect, trailing, trailing_style, TextAlign::End);
        let mut rest = rect;
        if drawn.size.width > 0.0 {
            let room = (drawn.size.width + style.gap).min(rect.size.width);
            rest.size.width -= room;
            if self.rtl {
                rest.origin.x += room;
            }
        }
        self.label(rest, text, style, TextAlign::Start);
    }

    pub fn icon(&mut self, rect: Rect, icon: Icon, style: &ResolvedStyle) {
        draw_icon(self.list, rect, icon, style.icon_size, style.foreground);
    }

    pub fn measure(&self, text: &str, style: &ResolvedStyle) -> f64 {
        self.text.width(text, &style.text)
    }
}

pub(crate) fn join_segment(
    style: &mut ResolvedStyle,
    rect: &mut Rect,
    index: usize,
    count: usize,
    orientation: Orientation,
    rtl: bool,
) {
    let last = index + 1 >= count;
    let corners = &mut style.radius;
    match orientation {
        Orientation::Horizontal => {
            if index > 0 {
                (corners.top_start, corners.bottom_start) = (0.0, 0.0);
                rect.size.width += style.border_width;
                if !rtl {
                    rect.origin.x -= style.border_width;
                }
            }
            if !last {
                (corners.top_end, corners.bottom_end) = (0.0, 0.0);
            }
        }
        Orientation::Vertical => {
            if index > 0 {
                (corners.top_start, corners.top_end) = (0.0, 0.0);
                rect.origin.y -= style.border_width;
                rect.size.height += style.border_width;
            }
            if !last {
                (corners.bottom_start, corners.bottom_end) = (0.0, 0.0);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Content<'a> {
    pub leading: Option<Icon>,
    pub label: &'a str,
    pub trailing: Option<Icon>,
}

impl<'a> Content<'a> {
    pub fn label(label: &'a str) -> Self {
        Self {
            label,
            ..Self::default()
        }
    }

    pub fn width(&self, style: &ResolvedStyle, measure: &dyn TextMeasure) -> f64 {
        let mut parts = Vec::with_capacity(3);
        if self.leading.is_some() {
            parts.push(style.icon_size);
        }
        if !self.label.is_empty() {
            parts.push(measure.width(self.label, &style.text));
        }
        if self.trailing.is_some() {
            parts.push(style.icon_size);
        }
        let gaps = parts.len().saturating_sub(1) as f64 * style.gap;
        parts.iter().sum::<f64>() + gaps
    }

    pub fn size(&self, style: &ResolvedStyle, measure: &dyn TextMeasure) -> Size {
        let width = self.width(style, measure) + style.padding.horizontal();
        let height = style.text.line_height.max(style.icon_size) + style.padding.vertical();
        Size::new(width.max(style.min_width), height.max(style.min_height))
    }

    pub fn draw(
        &self,
        cx: &mut PaintContext<'_>,
        rect: Rect,
        style: &ResolvedStyle,
        align: TextAlign,
    ) {
        self.draw_turning(cx, rect, style, align, None, None);
    }

    pub(crate) fn draw_turning(
        &self,
        cx: &mut PaintContext<'_>,
        rect: Rect,
        style: &ResolvedStyle,
        align: TextAlign,
        turn_ms: Option<u32>,
        mark: Option<usize>,
    ) {
        let width = self.width(style, cx.text);
        let excess = (width - rect.size.width).max(0.0);
        let mut x = align_x(rect, width - excess, align, cx.rtl);
        let mut parts: Vec<(Option<Icon>, &str, bool)> = Vec::with_capacity(3);
        if let Some(icon) = self.leading {
            parts.push((Some(icon), "", true));
        }
        if !self.label.is_empty() {
            parts.push((None, self.label, false));
        }
        if let Some(icon) = self.trailing {
            parts.push((Some(icon), "", false));
        }
        if cx.rtl {
            parts.reverse();
        }
        for (icon, text, leading) in parts {
            let part = match icon {
                Some(_) => style.icon_size,
                None => (cx.text.width(text, &style.text) - excess).max(0.0),
            };
            let slot = Rect::from_xywh(x, rect.origin.y, part, rect.size.height);
            match (icon, turn_ms.filter(|_| leading)) {
                (Some(_), Some(turn_ms)) => {
                    crate::feedback::loading::paint_loader(cx, slot, style, turn_ms);
                }
                (Some(icon), None) => cx.icon(slot, icon, style),
                (None, _) => {
                    let line = TextLine::new(text, style, false).mark(mark);
                    draw_text(cx.list, slot, &line, cx.text);
                }
            }
            x += part + style.gap;
        }
    }
}

pub(crate) fn choice_size(
    kind: ControlKind,
    label: &str,
    styles: &Styles,
    tokens: &DesignTokens,
    text: &dyn TextMeasure,
) -> Size {
    let indicator = styles.resolve(tokens, StyleQuery::new(kind, Slot::Root));
    if label.is_empty() {
        return Size::new(indicator.min_width, indicator.min_height);
    }
    let style = styles.resolve(tokens, StyleQuery::new(kind, Slot::Label));
    Size::new(
        indicator.min_width + style.gap + text.width(label, &style.text),
        indicator.min_height.max(style.text.line_height),
    )
}

pub(crate) fn paint_choice(
    cx: &mut PaintContext<'_>,
    kind: ControlKind,
    label: &str,
    state: VisualState,
    mark: impl FnOnce(&mut PaintContext<'_>, Rect),
) {
    let query = |slot| StyleQuery::new(kind, slot).state(state);
    let indicator = cx.style(query(Slot::Root));
    let bounds = cx.bounds;
    let size = Size::new(indicator.min_width, indicator.min_height);
    let x = if cx.rtl {
        bounds.max_x() - size.width
    } else {
        bounds.origin.x
    };
    let rect = Rect::new(
        Point::new(
            x,
            bounds.origin.y + (bounds.size.height - size.height) / 2.0,
        ),
        size,
    );
    cx.slot(rect, &indicator, |cx, _| mark(cx, rect));
    if label.is_empty() {
        return;
    }
    let style = cx.style(query(Slot::Label));
    let inset = size.width + style.gap;
    let x = if cx.rtl {
        bounds.origin.x
    } else {
        bounds.origin.x + inset
    };
    let text = Rect::new(
        Point::new(x, bounds.origin.y),
        Size::new((bounds.size.width - inset).max(0.0), bounds.size.height),
    );
    cx.slot(text, &style, |cx, inner| {
        cx.label(inner, label, &style, TextAlign::Start);
    });
}
