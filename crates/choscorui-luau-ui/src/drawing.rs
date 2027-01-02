use crate::content::readable;
use crate::live::Place;
use crate::modifiers::Call;
use crate::node::{Dressed, Node};
use crate::parse::{self, Parsed, field, kind_of};
use crate::theme::Look;
use choscorui::compose::view::{
    AnyView, Dynamic, Fill, Gradient, Live, Shape, ShapeView, Svg, UnitPoint, View,
};
use choscorui::core::{ColorRole, StrokeStyle, SvgDocument};
use choscorui_luau::mlua::Value;
use std::path::Path;
use std::rc::Rc;

type MakeShape = fn() -> Shape;

const SHAPES: [(&str, MakeShape); 5] = [
    ("rectangle", Shape::rectangle),
    ("rounded", || Shape::rounded(8.0)),
    ("capsule", Shape::capsule),
    ("ellipse", Shape::ellipse),
    ("circle", Shape::circle),
];

const POINTS: [(&str, UnitPoint); 9] = [
    ("center", UnitPoint::CENTER),
    ("top", UnitPoint::TOP),
    ("bottom", UnitPoint::BOTTOM),
    ("left", UnitPoint::LEFT),
    ("right", UnitPoint::RIGHT),
    ("topLeft", UnitPoint::TOP_LEFT),
    ("topRight", UnitPoint::TOP_RIGHT),
    ("bottomLeft", UnitPoint::BOTTOM_LEFT),
    ("bottomRight", UnitPoint::BOTTOM_RIGHT),
];

pub(crate) fn unit(value: &Value) -> Parsed<UnitPoint> {
    parse::name("place", value, &POINTS)
}

fn shape(value: &Value) -> Parsed<Shape> {
    parse::name("shape", value, &SHAPES).map(|make| make())
}

fn gradient(look: &Look, value: &Value) -> Parsed<Gradient> {
    let Value::Table(table) = value else {
        return Err(format!(
            "expected a gradient, such as {{ colors = {{ \"#ff0000\", \"#0000ff\" }} }}, got a {}",
            kind_of(value)
        ));
    };
    parse::only(table, &["colors", "stops", "from", "to", "center"])?;
    let point = |name| field(table, name, unit);
    let fills = field(table, "colors", |value| {
        parse::list(value, |color| look.fill(&parse::text(color)?))
    })?
    .unwrap_or_default();
    if fills.len() < 2 {
        return Err("give the gradient at least two colors".to_owned());
    }
    let stops = field(table, "stops", |value| parse::list(value, parse::share))?;
    if stops
        .as_ref()
        .is_some_and(|stops| stops.len() != fills.len())
    {
        return Err("give one stop for each color".to_owned());
    }
    let (from, to) = (point("from")?, point("to")?);
    let made = match point("center")? {
        Some(_) if from.is_some() || to.is_some() => {
            return Err("use from and to, or use center".to_owned());
        }
        Some(center) => Gradient::radial(center, fills.clone()),
        None => Gradient::linear(
            from.unwrap_or(UnitPoint::TOP),
            to.unwrap_or(UnitPoint::BOTTOM),
            fills.clone(),
        ),
    };
    Ok(match stops {
        Some(stops) => made.stops(stops.into_iter().zip(fills)),
        None => made,
    })
}

pub(crate) fn live_gradient(place: &Place, value: &Value) -> Live<Gradient> {
    let look = place.script.look.clone();
    let nothing = Gradient::radial(UnitPoint::CENTER, Vec::<Fill>::new());
    place.themed(value, nothing, move |value| gradient(&look, value))
}

pub(crate) fn live_fill(place: &Place, value: &Value, fallback: Fill) -> Live<Fill> {
    let look = place.script.look.clone();
    place.themed(value, fallback, move |value| {
        look.fill(&parse::text(value)?)
    })
}

pub(crate) fn shape_view(node: &Node) -> Option<AnyView> {
    let shape = match node.optional("radius", parse::length) {
        Some(radius) => Shape::rounded(radius),
        None => node.place.or_report(shape(&node.get("shape")))?,
    };
    let fill = |name| match node.get(name) {
        Value::Nil => None,
        value => Some(live_fill(
            &node.place.part(name),
            &value,
            ColorRole::Foreground.into(),
        )),
    };
    let stroke = fill("stroke");
    let filled = fill("fill");
    let plain = stroke.is_none() && filled.is_none() && node.get("gradient").is_nil();
    let mut view = ShapeView::from(shape);
    if let Some(fill) = filled.or(plain.then(|| Live::Value(ColorRole::Foreground.into()))) {
        view = view.fill(fill);
    }
    match node.get("gradient") {
        Value::Nil => {}
        value => view = view.gradient(live_gradient(&node.place.part("gradient"), &value)),
    }
    if let Some(stroke) = stroke {
        let mut style = StrokeStyle::new(node.optional("width", parse::length).unwrap_or(1.0));
        if let Some(dash) = node.optional("dash", |value| parse::list(value, parse::length)) {
            style.dash = dash;
        }
        view = view.stroke(stroke, style);
    }
    Some(view.into_any())
}

fn document(root: &Path, value: &Value) -> Parsed<Rc<SvgDocument>> {
    let text = match value {
        Value::Table(table) => {
            parse::only(table, &["text"])?;
            field(table, "text", parse::text)?.ok_or("expected a path or { text = ... }")?
        }
        path => {
            let (name, path) = readable(root, path)?;
            std::fs::read_to_string(path).map_err(|error| format!("{name}: {error}"))?
        }
    };
    SvgDocument::parse(&text)
        .map(Rc::new)
        .map_err(|error| error.to_string())
}

pub(crate) fn svg(node: &Node) -> AnyView {
    let root = node.place.script.root.clone();
    let source = node
        .place
        .part("source")
        .live(&node.get("source"), None, move |value| {
            document(&root, value).map(Some)
        });
    let label = node.label();
    let tint = match node.get("tint") {
        Value::Nil => Live::Value(ColorRole::Foreground.into()),
        value => live_fill(
            &node.place.part("tint"),
            &value,
            ColorRole::Foreground.into(),
        ),
    };
    Dynamic::new(move || {
        source
            .get()
            .map(|document| Svg::new(document, label.clone()).tint(tint.clone()))
    })
    .into_any()
}

pub(crate) fn modify(view: Dressed, name: &str, call: &Call) -> Result<Dressed, Dressed> {
    let place = &call.place;
    Ok(match name {
        "gradient" => view.background_gradient(live_gradient(place, &call.arg(1))),
        "blur" => match call.value(1, parse::length) {
            Some(radius) => view.backdrop_blur(radius),
            None => view,
        },
        "clip" => match call.arg(1) {
            Value::Nil => view.clip_shape(),
            value => match place.or_report(shape(&value)) {
                Some(shape) => view.clip_to(shape),
                None => view,
            },
        },
        _ => return Err(view),
    })
}
