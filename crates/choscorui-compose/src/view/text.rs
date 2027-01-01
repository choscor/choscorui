use super::View;
use super::env::{Env, Fill};
use super::find::Searched;
use super::host::Cx;
use super::modifier::update_style;
use super::state::{IntoLive, Live, State};
use choscorui_controls::{
    ControlContext, ControlEvent, CustomControl, ELLIPSIS, MeasureContext, PaintContext, TextAlign,
    TextLine, TextMarks, TextMeasure, TextOverflow, TextSelection, align_x, draw_text,
};
use choscorui_core::{
    Color, ColorRole, DesignTokens, Dirty, EventReply, FontFamily, FontSlant, FontWeight, Measured,
    Rect, SemanticNode, SemanticRole, SemanticState, Size, TextPreset, TextSize, Tracking,
    TypeSpec,
};
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::fmt::Display;
use std::ops::Range;
use std::rc::Rc;

#[derive(Clone)]
pub struct Localized {
    key: String,
    args: Vec<(String, Live<String>)>,
    count: Option<Live<u64>>,
}

impl Localized {
    pub fn new(key: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            args: Vec::new(),
            count: None,
        }
    }

    #[must_use]
    pub fn arg<M>(mut self, name: impl Into<String>, value: impl IntoTextArg<M>) -> Self {
        self.args.push((name.into(), value.into_arg()));
        self
    }

    #[must_use]
    pub fn count<M>(mut self, count: impl IntoLive<u64, M>) -> Self {
        self.count = Some(count.into_live());
        self
    }

    pub fn resolve(&self, env: &Env) -> String {
        let values: Vec<(String, String)> = self
            .args
            .iter()
            .map(|(name, value)| (name.clone(), value.get()))
            .collect();
        let args: Vec<(&str, &str)> = values
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        match &self.count {
            Some(count) => env.plural(&self.key, count.get(), &args),
            None => env.text(&self.key, &args),
        }
    }
}

impl std::fmt::Debug for Localized {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Localized").field("key", &self.key).finish()
    }
}

pub trait IntoTextArg<M> {
    fn into_arg(self) -> Live<String>;
}

impl<T: Display> IntoTextArg<super::state::Fixed> for T {
    fn into_arg(self) -> Live<String> {
        Live::Value(self.to_string())
    }
}

impl<R: Display, F: Fn() -> R + 'static> IntoTextArg<super::state::Reading> for F {
    fn into_arg(self) -> Live<String> {
        Live::Computed(Rc::new(move || self().to_string()))
    }
}

impl<T> IntoTextArg<super::state::Handle> for State<T>
where
    T: Display + Clone + PartialEq + Default + 'static,
{
    fn into_arg(self) -> Live<String> {
        Live::Computed(Rc::new(move || self.get().to_string()))
    }
}

#[macro_export]
macro_rules! t {
    ($key:expr) => {
        $crate::view::Localized::new($key)
    };
    ($key:expr, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::view::Localized::new($key)$(.arg(stringify!($name), $value))+
    };
}

#[derive(Clone, Debug)]
pub enum TextContent {
    Plain(String),
    Localized(Localized),
}

impl TextContent {
    pub fn resolve(&self, env: &Env) -> String {
        match self {
            Self::Plain(text) => text.clone(),
            Self::Localized(localized) => localized.resolve(env),
        }
    }
}

impl From<&str> for TextContent {
    fn from(text: &str) -> Self {
        Self::Plain(text.to_owned())
    }
}

impl From<String> for TextContent {
    fn from(text: String) -> Self {
        Self::Plain(text)
    }
}

impl From<Localized> for TextContent {
    fn from(localized: Localized) -> Self {
        Self::Localized(localized)
    }
}

pub struct Text {
    content: Live<TextContent>,
    align: TextAlign,
    wrap: bool,
}

impl Text {
    pub fn new<M>(content: impl IntoLive<TextContent, M>) -> Self {
        Self {
            content: content.into_live(),
            align: TextAlign::Start,
            wrap: true,
        }
    }

    #[must_use]
    pub fn align(mut self, align: TextAlign) -> Self {
        self.align = align;
        self
    }

    #[must_use]
    pub fn single_line(mut self) -> Self {
        self.wrap = false;
        self
    }
}

#[derive(Clone, Debug)]
struct TextData {
    content: String,
    preset: Option<TextPreset>,
    family: Option<FontFamily>,
    weight: Option<FontWeight>,
    tracking: Option<Tracking>,
    foreground: Option<Fill>,
    italic: bool,
    underline: bool,
    strikethrough: bool,
    line_limit: Option<usize>,
    line_spacing: f64,
    marks: TextMarks,
    align: TextAlign,
    wrap: bool,
}

struct TextLines {
    ranges: Vec<Range<usize>>,
    cut: bool,
}

impl TextLines {
    fn shown<'a>(&self, content: &'a str, index: usize) -> Cow<'a, str> {
        let line = &self.ranges[index];
        let text = &content[line.clone()];
        let ends = self.cut && index + 1 == self.ranges.len() && line.end < content.len();
        if ends {
            Cow::Owned(format!("{text}{ELLIPSIS}"))
        } else {
            Cow::Borrowed(text)
        }
    }
}

impl TextData {
    fn spec(&self, tokens: &DesignTokens) -> TypeSpec {
        let mut spec = match self.preset {
            Some(preset) => tokens.preset(preset),
            None => tokens.text(TextSize::Sm, FontWeight::REGULAR),
        };
        if let Some(family) = self.family {
            spec = spec.with_family(family);
        }
        if let Some(weight) = self.weight {
            spec = spec.with_weight(weight);
        }
        if let Some(tracking) = self.tracking {
            spec = spec.with_tracking(tracking);
        }
        if self.italic {
            spec.slant = FontSlant::Italic;
        }
        spec.line_height += self.line_spacing;
        spec
    }

    fn color(&self, tokens: &DesignTokens) -> Color {
        match self.foreground {
            Some(fill) => fill.resolve(tokens),
            None => tokens.color(self.preset.map_or(ColorRole::Foreground, TextPreset::color)),
        }
    }
}

fn wrap_ranges(text: &str, width: f64, measure: &dyn Fn(&str) -> f64) -> Vec<Range<usize>> {
    let mut lines = Vec::new();
    let mut at = 0;
    for paragraph in text.split('\n') {
        let mut line = at..at;
        for word in paragraph.split(' ') {
            let end = at + word.len();
            if line.is_empty() || measure(&text[line.start..end]) > width {
                if !line.is_empty() {
                    lines.push(line);
                }
                line = at..end;
            } else {
                line.end = end;
            }
            at = end + 1;
        }
        lines.push(line);
    }
    lines
}

pub(super) fn wrap_lines(text: &str, width: f64, measure: &dyn Fn(&str) -> f64) -> Vec<String> {
    wrap_ranges(text, width, measure)
        .into_iter()
        .map(|line| text[line].to_owned())
        .collect()
}

struct TextLeaf {
    data: Rc<RefCell<TextData>>,
    selection: Option<TextSelection>,
    found: Rc<Cell<Option<Rect>>>,
}

impl TextLeaf {
    fn lines(&self, spec: &TypeSpec, width: f64, measure: &dyn TextMeasure) -> TextLines {
        let data = self.data.borrow();
        let content = &data.content;
        let wraps = data.wrap && width.is_finite() && measure.width(content, spec) > width;
        let mut ranges = if wraps {
            wrap_ranges(content, width, &|line| measure.width(line, spec))
        } else {
            let mut start = 0;
            content
                .split('\n')
                .map(|line| {
                    let range = start..start + line.len();
                    start = range.end + 1;
                    range
                })
                .collect()
        };
        let limit = data.line_limit.unwrap_or(usize::MAX);
        let cut = ranges.len() > limit;
        ranges.truncate(limit);
        if let Some(last) = ranges.last_mut().filter(|_| cut) {
            let rest = &content[last.start..];
            last.end = last.start + rest.find('\n').unwrap_or(rest.len());
        }
        TextLines { ranges, cut }
    }

    fn mark_rect(&self, cx: &MeasureContext<'_>, bounds: Rect) -> Option<Rect> {
        let mark = self.data.borrow().marks.active_range()?;
        let (spec, align) = {
            let data = self.data.borrow();
            (data.spec(cx.tokens), data.align)
        };
        let lines = self.lines(&spec, bounds.size.width + 0.5, cx.text).ranges;
        let index = lines.partition_point(|line| line.end <= mark.start);
        let line = lines.get(index)?.clone();
        let part = mark.start..mark.end.min(line.end);
        let place = Place {
            content: &self.data.borrow().content,
            spec: &spec,
            align,
            rtl: cx.rtl(),
            bounds,
            measure: cx.text,
        };
        Some(place.rect(index, &line, &part))
    }
}

struct Place<'a> {
    content: &'a str,
    spec: &'a TypeSpec,
    align: TextAlign,
    rtl: bool,
    bounds: Rect,
    measure: &'a dyn TextMeasure,
}

impl Place<'_> {
    fn rect(&self, index: usize, line: &Range<usize>, part: &Range<usize>) -> Rect {
        let width = |range: Range<usize>| self.measure.width(&self.content[range], self.spec);
        let total = width(line.clone());
        let left = align_x(self.bounds, total, self.align, self.rtl);
        let (before, long) = (width(line.start..part.start), width(part.clone()));
        let x = if self.rtl {
            left + total - before - long
        } else {
            left + before
        };
        let y = self.bounds.origin.y + self.spec.line_height * index as f64;
        Rect::from_xywh(x, y, long, self.spec.line_height)
    }
}

impl CustomControl for TextLeaf {
    fn measure(&mut self, cx: &MeasureContext<'_>) -> Measured {
        let spec = self.data.borrow().spec(cx.tokens);
        let lines = self.lines(&spec, cx.constraints.max.width, cx.text);
        let content = &self.data.borrow().content;
        let width = (0..lines.ranges.len())
            .map(|index| cx.text.width(&lines.shown(content, index), &spec))
            .fold(0.0, f64::max);
        let count = lines.ranges.len().max(1) as f64;
        Measured {
            size: Size::new(width.ceil(), spec.line_height * count),
            baseline: Some(spec.baseline()),
        }
    }

    fn arrange(&mut self, cx: &MeasureContext<'_>, bounds: Rect) {
        self.found.set(self.mark_rect(cx, bounds));
        if let Some(selection) = &mut self.selection {
            selection.set_text(&self.data.borrow().content);
        }
    }

    fn event(&mut self, cx: &mut ControlContext<'_>, event: &ControlEvent) -> EventReply {
        match &mut self.selection {
            Some(selection) => selection.event(cx, event),
            None => EventReply::Continue,
        }
    }

    fn paint(&self, cx: &mut PaintContext<'_>) {
        let (spec, color, align) = {
            let data = self.data.borrow();
            (data.spec(cx.tokens), data.color(cx.tokens), data.align)
        };
        let bounds = cx.bounds;
        let lines = self.lines(&spec, bounds.size.width + 0.5, cx.text);
        if let Some(selection) = &self.selection {
            selection.paint(cx, &lines.ranges, &spec, align);
        }
        let data = self.data.borrow();
        let content = &data.content;
        if !data.marks.is_empty() {
            data.marks.paint(cx, &lines.ranges, |cx, index, part| {
                let place = Place {
                    content,
                    spec: &spec,
                    align,
                    rtl: cx.rtl,
                    bounds,
                    measure: cx.text,
                };
                place.rect(index, &lines.ranges[index], &part)
            });
        }
        for index in 0..lines.ranges.len() {
            let rect = Rect::from_xywh(
                bounds.origin.x,
                bounds.origin.y + spec.line_height * index as f64,
                bounds.size.width,
                spec.line_height,
            );
            let shown = lines.shown(content, index);
            let line = TextLine {
                text: &shown,
                spec,
                color,
                align,
                rtl: cx.rtl,
                underline: data.underline,
                mark: None,
                overflow: TextOverflow::Ellipsis,
            };
            let drawn = draw_text(cx.list, rect, &line, cx.text);
            if data.strikethrough && !shown.is_empty() {
                let y = rect.origin.y + spec.baseline() - spec.size * 0.3;
                let thickness = (spec.size / 14.0).max(1.0);
                let strike = Rect::from_xywh(drawn.origin.x, y, drawn.size.width, thickness);
                cx.list.fill_rect(strike, color);
            }
        }
    }

    fn semantics(&self) -> SemanticNode {
        SemanticNode {
            role: SemanticRole::StaticText,
            name: self.data.borrow().content.clone(),
            description: String::new(),
            value: None,
            state: SemanticState::default(),
            relations: Vec::new(),
            actions: Vec::new(),
            text: None,
        }
    }

    fn focusable(&self) -> bool {
        self.selection.is_some()
    }

    fn tab_stop(&self) -> bool {
        false
    }
}

impl View for Text {
    fn mount(self, cx: &mut Cx) {
        let env = cx.env.clone();
        let data = Rc::new(RefCell::new(TextData {
            content: String::new(),
            preset: None,
            family: None,
            weight: None,
            tracking: None,
            foreground: None,
            italic: false,
            underline: false,
            strikethrough: false,
            line_limit: env.text_env().line_limit,
            line_spacing: env.text_env().line_spacing,
            marks: TextMarks::default(),
            align: self.align,
            wrap: self.wrap,
        }));
        let found: Rc<Cell<Option<Rect>>> = Rc::default();
        let node = cx.control(Box::new(TextLeaf {
            data: data.clone(),
            selection: env.text_env().selectable.then(TextSelection::new),
            found: found.clone(),
        }));
        cx.inner.data(node).text = true;
        if self.wrap {
            update_style(cx.inner, node, |style| style.shrink = true);
        }
        let content = self.content;
        let shared = data.clone();
        let content_env = env.clone();
        cx.react(move |inner| {
            let text = content.get().resolve(&content_env);
            let changed = shared.borrow().content != text;
            if changed {
                shared.borrow_mut().content = text;
                inner.touch(node, Dirty::LAYOUT.with(Dirty::SEMANTICS));
                if let Some(find) = &content_env.text_env().find {
                    find.text_changed();
                }
            }
        });
        if let Some(find) = &env.text_env().find {
            let (read, mark) = (data.clone(), data.clone());
            find.add(
                cx,
                Searched {
                    node,
                    text: Rc::new(move || read.borrow().content.clone()),
                    mark: Rc::new(move |marks| mark.borrow_mut().marks = marks),
                    place: Rc::new(move || found.get()),
                },
            );
        }
        let style = env.text_env().clone();
        if let Some(fill) = style.foreground.clone() {
            let shared = data.clone();
            cx.animate_fill(&env, node, fill, move |inner, fill| {
                shared.borrow_mut().foreground = Some(fill);
                inner.touch(node, Dirty::PAINT);
            });
        }
        cx.react(move |inner| {
            let preset = style.preset.as_ref().map(Live::get);
            let family = style.family.as_ref().map(Live::get);
            let weight = style.weight.as_ref().map(Live::get);
            let tracking = style.tracking.as_ref().map(Live::get);
            let on = |live: &Option<Live<bool>>| live.as_ref().is_some_and(Live::get);
            let italic = on(&style.italic);
            let (underline, strikethrough) = (on(&style.underline), on(&style.strikethrough));
            let mut current = data.borrow_mut();
            let layout = current.italic != italic
                || current.preset != preset
                || current.family != family
                || current.weight != weight
                || current.tracking != tracking;
            current.preset = preset;
            current.family = family;
            current.weight = weight;
            current.tracking = tracking;
            current.italic = italic;
            let lines = (current.underline, current.strikethrough) != (underline, strikethrough);
            current.underline = underline;
            current.strikethrough = strikethrough;
            drop(current);
            if lines {
                inner.touch(node, Dirty::PAINT);
            }
            if layout {
                inner.touch(node, Dirty::LAYOUT);
            }
        });
    }
}
