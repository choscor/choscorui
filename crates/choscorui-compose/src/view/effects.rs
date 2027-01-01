use super::env::Fill;
use super::host::{Cx, Inner, Layer};
use super::state::{IntoLive, Live};
use super::transition::UnitPoint;
use super::{View, text::TextContent};
use choscorui_controls::{
    ControlContext, ControlEvent, CustomControl, EditCommand, MeasureContext, PaintContext,
};
use choscorui_core::{
    Color, ColorRole, DesignTokens, Dirty, DisplayList, DisplayListError, EventReply, FillRule,
    GradientStop, Measured, NodeId, Paint, Path, Point, Rect, SemanticNode, SemanticRole,
    SemanticState, Size, StrokeStyle, SvgDocument,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub(crate) type Attach = Box<dyn FnOnce(&mut Cx, NodeId)>;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Spread {
    Linear(UnitPoint, UnitPoint),
    Radial(UnitPoint),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Gradient {
    spread: Spread,
    stops: Vec<(f64, Fill)>,
}

fn even<F: Into<Fill>>(colors: impl IntoIterator<Item = F>) -> Vec<(f64, Fill)> {
    let colors: Vec<Fill> = colors.into_iter().map(Into::into).collect();
    let last = colors.len().saturating_sub(1).max(1) as f64;
    colors
        .into_iter()
        .enumerate()
        .map(|(index, color)| (index as f64 / last, color))
        .collect()
}

impl Gradient {
    fn none() -> Self {
        Self {
            spread: Spread::Radial(UnitPoint::CENTER),
            stops: Vec::new(),
        }
    }

    pub fn linear<F: Into<Fill>>(
        start: UnitPoint,
        end: UnitPoint,
        colors: impl IntoIterator<Item = F>,
    ) -> Self {
        Self {
            spread: Spread::Linear(start, end),
            stops: even(colors),
        }
    }

    pub fn radial<F: Into<Fill>>(center: UnitPoint, colors: impl IntoIterator<Item = F>) -> Self {
        Self {
            spread: Spread::Radial(center),
            stops: even(colors),
        }
    }

    #[must_use]
    pub fn stops<F: Into<Fill>>(mut self, stops: impl IntoIterator<Item = (f64, F)>) -> Self {
        self.stops = stops
            .into_iter()
            .map(|(offset, color)| (offset.clamp(0.0, 1.0), color.into()))
            .collect();
        self.stops.sort_by(|a, b| a.0.total_cmp(&b.0));
        self
    }

    fn paint(&self, bounds: Rect, tokens: &DesignTokens) -> Paint {
        let stops: Vec<GradientStop> = self
            .stops
            .iter()
            .map(|(offset, fill)| GradientStop {
                offset: *offset,
                color: fill.resolve(tokens),
            })
            .collect();
        if let [only] = stops[..] {
            return Paint::Solid(only.color);
        }
        let at = |point: UnitPoint| {
            Point::new(
                bounds.min_x() + bounds.size.width * point.x,
                bounds.min_y() + bounds.size.height * point.y,
            )
        };
        match self.spread {
            Spread::Linear(start, end) => Paint::LinearGradient {
                start: at(start),
                end: at(end),
                stops,
            },
            Spread::Radial(center) => Paint::RadialGradient {
                center: at(center),
                radius: bounds.size.width.max(bounds.size.height) / 2.0,
                stops,
            },
        }
    }

    pub(super) fn draw(
        &self,
        list: &mut DisplayList,
        path: Path,
        bounds: Rect,
        tokens: &DesignTokens,
    ) -> Result<(), DisplayListError> {
        if self.stops.is_empty() || bounds.is_empty() {
            return Ok(());
        }
        list.fill_path(path, self.paint(bounds, tokens), FillRule::NonZero)
    }
}

#[derive(Clone)]
enum Outline {
    Rectangle(f64),
    Capsule,
    Ellipse,
    Circle,
    Custom(Rc<dyn Fn(Rect) -> Path>),
}

#[derive(Clone)]
pub struct Shape(Outline);

impl std::fmt::Debug for Shape {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self.0 {
            Outline::Rectangle(_) => "Shape::Rectangle",
            Outline::Capsule => "Shape::Capsule",
            Outline::Ellipse => "Shape::Ellipse",
            Outline::Circle => "Shape::Circle",
            Outline::Custom(_) => "Shape::Custom",
        })
    }
}

impl Shape {
    pub fn rectangle() -> Self {
        Self(Outline::Rectangle(0.0))
    }

    pub fn rounded(radius: f64) -> Self {
        Self(Outline::Rectangle(radius.max(0.0)))
    }

    pub fn capsule() -> Self {
        Self(Outline::Capsule)
    }

    pub fn ellipse() -> Self {
        Self(Outline::Ellipse)
    }

    pub fn circle() -> Self {
        Self(Outline::Circle)
    }

    pub fn path(path: impl Fn(Rect) -> Path + 'static) -> Self {
        Self(Outline::Custom(Rc::new(path)))
    }

    pub(super) fn outline(&self, bounds: Rect) -> Path {
        let short = bounds.size.width.min(bounds.size.height);
        match &self.0 {
            Outline::Rectangle(radius) if *radius <= 0.0 => Path::rect(bounds),
            Outline::Rectangle(radius) => Path::rounded_rect(bounds, *radius),
            Outline::Capsule => Path::rounded_rect(bounds, short / 2.0),
            Outline::Ellipse => Path::ellipse(bounds),
            Outline::Circle => {
                let center = bounds.center();
                Path::ellipse(Rect::from_xywh(
                    center.x - short / 2.0,
                    center.y - short / 2.0,
                    short,
                    short,
                ))
            }
            Outline::Custom(path) => path(bounds),
        }
    }

    pub fn fill<M>(self, fill: impl IntoLive<Fill, M>) -> ShapeView {
        ShapeView::from(self).fill(fill)
    }

    pub fn gradient<M>(self, gradient: impl IntoLive<Gradient, M>) -> ShapeView {
        ShapeView::from(self).gradient(gradient)
    }

    pub fn stroke<M>(self, fill: impl IntoLive<Fill, M>, style: StrokeStyle) -> ShapeView {
        ShapeView::from(self).stroke(fill, style)
    }
}

impl View for Shape {
    fn mount(self, cx: &mut Cx) {
        cx.mount(self.fill(ColorRole::Foreground));
    }
}

pub struct ShapeView {
    shape: Shape,
    fill: Option<Live<Fill>>,
    gradient: Option<Live<Gradient>>,
    stroke: Option<(Live<Fill>, StrokeStyle)>,
}

impl From<Shape> for ShapeView {
    fn from(shape: Shape) -> Self {
        Self {
            shape,
            fill: None,
            gradient: None,
            stroke: None,
        }
    }
}

impl ShapeView {
    #[must_use]
    pub fn fill<M>(mut self, fill: impl IntoLive<Fill, M>) -> Self {
        self.fill = Some(fill.into_live());
        self
    }

    #[must_use]
    pub fn gradient<M>(mut self, gradient: impl IntoLive<Gradient, M>) -> Self {
        self.gradient = Some(gradient.into_live());
        self
    }

    #[must_use]
    pub fn stroke<M>(mut self, fill: impl IntoLive<Fill, M>, style: StrokeStyle) -> Self {
        self.stroke = Some((fill.into_live(), style));
        self
    }
}

type Draw = Box<dyn Fn(&mut DisplayList, Rect, &DesignTokens) -> Result<(), DisplayListError>>;

struct Drawing {
    draw: Draw,
    natural: Option<Size>,
    label: Rc<RefCell<String>>,
}

impl CustomControl for Drawing {
    fn measure(&mut self, cx: &MeasureContext<'_>) -> Measured {
        let fill = |min: f64, max: f64| if max.is_finite() { max } else { min };
        let (min, max) = (cx.constraints.min, cx.constraints.max);
        Measured::new(match self.natural {
            Some(natural) => cx.constraints.constrain(natural),
            None => Size::new(fill(min.width, max.width), fill(min.height, max.height)),
        })
    }

    fn event(&mut self, _cx: &mut ControlContext<'_>, _event: &ControlEvent) -> EventReply {
        EventReply::Continue
    }

    fn paint(&self, cx: &mut PaintContext<'_>) {
        let _ = (self.draw)(cx.list, cx.bounds, cx.tokens);
    }

    fn semantics(&self) -> SemanticNode {
        SemanticNode {
            role: SemanticRole::Image,
            name: self.label.borrow().clone(),
            description: String::new(),
            value: None,
            state: SemanticState::default(),
            relations: Vec::new(),
            actions: Vec::new(),
            text: None,
        }
    }

    fn focusable(&self) -> bool {
        false
    }
}

fn drawing(cx: &mut Cx, draw: Draw, natural: Option<Size>) -> (NodeId, Rc<RefCell<String>>) {
    let label: Rc<RefCell<String>> = Rc::default();
    let node = cx.control(Box::new(Drawing {
        draw,
        natural,
        label: label.clone(),
    }));
    (node, label)
}

fn held(fill: Live<Fill>) -> (Rc<Cell<Fill>>, Live<Fill>) {
    (Rc::new(Cell::new(Color::TRANSPARENT.into())), fill)
}

impl View for ShapeView {
    fn mount(self, cx: &mut Cx) {
        let fill = self.fill.map(held);
        let stroke = self.stroke.map(|(fill, style)| (held(fill), style));
        let shape = self.shape;
        let gradient: Rc<RefCell<Option<Gradient>>> = Rc::default();
        let spread = gradient.clone();
        let filled = fill.as_ref().map(|(cell, _)| cell.clone());
        let stroked = stroke
            .as_ref()
            .map(|((cell, _), style)| (cell.clone(), style.clone()));
        let (node, _) = drawing(
            cx,
            Box::new(move |list, bounds, tokens| {
                if bounds.is_empty() {
                    return Ok(());
                }
                if let Some(fill) = &filled {
                    let color = fill.get().resolve(tokens);
                    list.fill_path(shape.outline(bounds), color.into(), FillRule::NonZero)?;
                }
                if let Some(gradient) = &*spread.borrow() {
                    gradient.draw(list, shape.outline(bounds), bounds, tokens)?;
                }
                if let Some((fill, style)) = &stroked {
                    let color = fill.get().resolve(tokens);
                    let inside = bounds.inset(style.width / 2.0);
                    list.stroke_path(shape.outline(inside), color.into(), style.clone())?;
                }
                Ok(())
            }),
            None,
        );
        cx.inner.data(node).silent = true;
        if let Some(live) = self.gradient {
            cx.bind(live, move |inner, now| {
                *gradient.borrow_mut() = Some(now);
                inner.touch(node, Dirty::PAINT);
            });
        }
        for (cell, live) in fill.into_iter().chain(stroke.map(|(fill, _)| fill)) {
            cx.bind(live, move |inner, fill| {
                cell.set(fill);
                inner.touch(node, Dirty::PAINT);
            });
        }
    }
}

pub struct Svg {
    document: Rc<SvgDocument>,
    label: Live<TextContent>,
    tint: Live<Fill>,
}

impl Svg {
    pub fn new<L>(
        document: impl Into<Rc<SvgDocument>>,
        label: impl IntoLive<TextContent, L>,
    ) -> Self {
        Self {
            document: document.into(),
            label: label.into_live(),
            tint: Live::Value(ColorRole::Foreground.into()),
        }
    }

    #[must_use]
    pub fn tint<M>(mut self, tint: impl IntoLive<Fill, M>) -> Self {
        self.tint = tint.into_live();
        self
    }
}

impl View for Svg {
    fn mount(self, cx: &mut Cx) {
        let (tint, live) = held(self.tint);
        let (document, used) = (self.document, tint.clone());
        let natural = document.view_box.size;
        let (node, label) = drawing(
            cx,
            Box::new(move |list, bounds, tokens| {
                document.draw(list, bounds, used.get().resolve(tokens))
            }),
            Some(natural),
        );
        let env = cx.env().clone();
        cx.bind(self.label, move |inner, text| {
            *label.borrow_mut() = text.resolve(&env);
            inner.touch(node, Dirty::SEMANTICS);
        });
        cx.bind(live, move |inner, fill| {
            tint.set(fill);
            inner.touch(node, Dirty::PAINT);
        });
    }
}

pub(super) fn layer(layer: Layer) -> Attach {
    Box::new(move |cx, node| {
        cx.inner.data(node).decor.layers.push(layer);
        cx.inner.touch(node, Dirty::PAINT);
    })
}

pub(super) fn gradient(gradient: Live<Gradient>) -> Attach {
    Box::new(move |cx, node| {
        let layers = &mut cx.inner.data(node).decor.layers;
        let at = layers.len();
        layers.push(Layer::Gradient(Gradient::none()));
        cx.bind(gradient, move |inner, gradient| {
            inner.data(node).decor.layers[at] = Layer::Gradient(gradient);
            inner.touch(node, Dirty::PAINT);
        });
    })
}

pub(super) fn clip(shape: Shape) -> Attach {
    Box::new(move |cx, node| cx.inner.data(node).decor.shape = Some(shape))
}

pub(super) fn order(order: i32) -> Attach {
    Box::new(move |cx, node| {
        let _ = cx.inner.tree.set_order(node, order);
        cx.inner.touch(node, Dirty::PAINT);
    })
}

pub(super) fn span(columns: usize, rows: usize) -> Attach {
    Box::new(move |cx, node| {
        cx.inner.data(node).span = Some((columns.max(1), rows.max(1)));
        cx.inner.children_changed(cx.parent);
    })
}

pub(super) fn hit_testing(enabled: Live<bool>) -> Attach {
    Box::new(move |cx, node| {
        cx.bind(enabled, move |inner: &mut Inner, enabled| {
            let _ = inner.tree.set_hit_testable(node, enabled);
        });
    })
}

pub(super) fn appear(action: Rc<dyn Fn()>) -> Attach {
    Box::new(move |_, _| action())
}

pub(super) fn disappear(action: Rc<dyn Fn()>) -> Attach {
    Box::new(move |cx, _| {
        let scope = cx.scope;
        cx.inner
            .on_dispose(scope, Box::new(move |_: &mut Inner| action()));
    })
}

pub(super) fn combine() -> Attach {
    Box::new(|cx, node| {
        let access = &mut cx.inner.data(node).access;
        access.combined = true;
        cx.inner.touch(node, Dirty::SEMANTICS);
    })
}

pub(super) fn edits(
    command: EditCommand,
    action: impl Fn(&Cx) -> Rc<dyn Fn() -> bool> + 'static,
) -> Attach {
    Box::new(move |cx, node| {
        let action = action(cx);
        cx.inner.data(node).edits.push((command, action));
    })
}

pub(super) fn copies(command: EditCommand, text: impl Fn() -> Option<String> + 'static) -> Attach {
    let text = Rc::new(text);
    edits(command, move |cx| {
        let (services, log, text) = (
            cx.env().services().clone(),
            cx.env().log().clone(),
            text.clone(),
        );
        Rc::new(move || {
            let Some(text) = text() else {
                return false;
            };
            if let Err(error) = services.set_clipboard_text(&text) {
                log.warn("choscorui.clipboard", &format!("a copy failed: {error}"));
            }
            true
        })
    })
}

pub(super) fn pastes(action: impl Fn(String) + 'static) -> Attach {
    let action = Rc::new(action);
    edits(EditCommand::Paste, move |cx| {
        let (services, action) = (cx.env().services().clone(), action.clone());
        Rc::new(move || match services.clipboard_text() {
            Ok(Some(text)) => {
                action(text);
                true
            }
            _ => false,
        })
    })
}

impl Inner {
    pub(super) fn run_edit(&self, command: EditCommand) -> bool {
        std::iter::successors(self.tree.focus(), |node| self.tree.parent(*node))
            .filter_map(|node| self.nodes.get(&node))
            .flat_map(|data| &data.edits)
            .filter(|(known, _)| *known == command)
            .map(|(_, action)| action.clone())
            .collect::<Vec<_>>()
            .into_iter()
            .any(|action| action())
    }
}
