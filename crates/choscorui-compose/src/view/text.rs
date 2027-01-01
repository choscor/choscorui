use super::View;
use super::env::{Env, Fill};
use super::host::Cx;
use super::modifier::update_style;
use super::state::{IntoLive, Live, State};
use choscorui_controls::{
    ControlContext, ControlEvent, CustomControl, MeasureContext, PaintContext, TextAlign, TextLine,
    TextMeasure, TextOverflow, TextSelection, draw_text,
};
use choscorui_core::{
    Color, ColorRole, DesignTokens, Dirty, EventReply, FontWeight, Measured, Rect, SemanticNode,
    SemanticRole, SemanticState, Size, TextPreset, TextSize, Tracking, TypeSpec,
};
use std::cell::RefCell;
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
    weight: Option<FontWeight>,
    tracking: Option<Tracking>,
    foreground: Option<Fill>,
    align: TextAlign,
    wrap: bool,
}

impl TextData {
    fn spec(&self, tokens: &DesignTokens) -> TypeSpec {
        let mut spec = match self.preset {
            Some(preset) => tokens.preset(preset),
            None => tokens.text(TextSize::Sm, FontWeight::REGULAR),
        };
        if let Some(weight) = self.weight {
            spec = spec.with_weight(weight);
        }
        if let Some(tracking) = self.tracking {
            spec = spec.with_tracking(tracking);
        }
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
}

impl TextLeaf {
    fn lines(&self, spec: &TypeSpec, width: f64, measure: &dyn TextMeasure) -> Vec<Range<usize>> {
        let data = self.data.borrow();
        if data.wrap && width.is_finite() && measure.width(&data.content, spec) > width {
            return wrap_ranges(&data.content, width, &|line| measure.width(line, spec));
        }
        let mut start = 0;
        data.content
            .split('\n')
            .map(|line| {
                let range = start..start + line.len();
                start = range.end + 1;
                range
            })
            .collect()
    }
}

impl CustomControl for TextLeaf {
    fn measure(&mut self, cx: &MeasureContext<'_>) -> Measured {
        let spec = self.data.borrow().spec(cx.tokens);
        let lines = self.lines(&spec, cx.constraints.max.width, cx.text);
        let content = &self.data.borrow().content;
        let width = lines
            .iter()
            .map(|line| cx.text.width(&content[line.clone()], &spec))
            .fold(0.0, f64::max);
        let count = lines.len().max(1) as f64;
        Measured {
            size: Size::new(width.ceil(), spec.line_height * count),
            baseline: Some(spec.baseline()),
        }
    }

    fn arrange(&mut self, _cx: &MeasureContext<'_>, _bounds: Rect) {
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
            selection.paint(cx, &lines, &spec, align);
        }
        let content = &self.data.borrow().content;
        for (index, line) in lines.iter().enumerate() {
            let rect = Rect::from_xywh(
                bounds.origin.x,
                bounds.origin.y + spec.line_height * index as f64,
                bounds.size.width,
                spec.line_height,
            );
            let line = TextLine {
                text: &content[line.clone()],
                spec,
                color,
                align,
                rtl: cx.rtl,
                underline: false,
                mark: None,
                overflow: TextOverflow::Ellipsis,
            };
            draw_text(cx.list, rect, &line, cx.text);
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
            weight: None,
            tracking: None,
            foreground: None,
            align: self.align,
            wrap: self.wrap,
        }));
        let node = cx.control(Box::new(TextLeaf {
            data: data.clone(),
            selection: env.text_env().selectable.then(TextSelection::new),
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
            }
        });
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
            let weight = style.weight.as_ref().map(Live::get);
            let tracking = style.tracking.as_ref().map(Live::get);
            let mut current = data.borrow_mut();
            let layout = current.preset != preset
                || current.weight != weight
                || current.tracking != tracking;
            current.preset = preset;
            current.weight = weight;
            current.tracking = tracking;
            drop(current);
            if layout {
                inner.touch(node, Dirty::LAYOUT);
            }
        });
    }
}
