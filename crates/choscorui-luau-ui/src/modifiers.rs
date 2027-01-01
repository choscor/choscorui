use crate::live::Place;
use crate::node::{Dressed, build};
use crate::parse::{self, Parsed, check_fields, field};
use crate::problem::Site;
use crate::script::Phase;
use crate::theme::{CONTROLS, PLAIN, PlainStyle};
use choscorui::compose::view::{
    AnyView, Corner, Edges, Fill, Frame, Live, Styled, TextContent, View,
};
use choscorui::core::{Axis, Color, FontWeight, TextPreset};
use choscorui_luau::mlua::{Table, Value};
use std::rc::Rc;

struct Call {
    place: Place,
    args: Table,
    given: usize,
}

impl Call {
    fn arg(&self, index: usize) -> Value {
        self.args.raw_get(index).unwrap_or(Value::Nil)
    }

    fn live<T: Clone + 'static>(
        &self,
        fallback: T,
        parse: impl Fn(&Value) -> Parsed<T> + 'static,
    ) -> Live<T> {
        self.place.live(&self.arg(1), fallback, parse)
    }

    fn fill(&self) -> Live<Fill> {
        let look = self.place.script.look.clone();
        self.place.themed(
            &self.arg(1),
            Fill::Color(Color::TRANSPARENT),
            move |value| look.fill(&parse::text(value)?),
        )
    }

    fn text(&self) -> Live<TextContent> {
        self.live(String::new(), parse::text).map(TextContent::from)
    }
}

pub(crate) fn apply(place: &Place, kind: &str, table: &Table, view: AnyView) -> AnyView {
    let calls: Vec<(String, Call)> = table
        .raw_get::<Table>("__modifiers")
        .map(|calls| calls.sequence_values::<Table>().flatten().collect())
        .unwrap_or_else(|_| Vec::new())
        .into_iter()
        .map(|args: Table| {
            let name: String = args.raw_get("name").unwrap_or_default();
            let site = Site {
                file: args.raw_get("file").unwrap_or_default(),
                line: args.raw_get("line").unwrap_or_default(),
            };
            let call = Call {
                place: Place::new(&place.script, site, format!("{kind}:{name}")),
                given: args.raw_get("count").unwrap_or_default(),
                args,
            };
            (name, call)
        })
        .collect();
    let named = calls
        .iter()
        .rfind(|(name, _)| name == "style")
        .and_then(|(_, call)| {
            let name = call.place.or_report(parse::text(&call.arg(1)))?;
            let look = &call.place.script.look;
            call.place.or_report(look.check_style(kind, &name))?;
            Some(name)
        });
    let mut styled = Styled::new(view);
    if PLAIN.contains(&kind) {
        styled = plain(place, kind, named, styled);
    } else if let Some((control, kind)) = CONTROLS.iter().find(|(name, _)| *name == kind) {
        let width = (*control == "Slider")
            .then(|| fixed_width(&calls))
            .flatten();
        if named.is_some() || width.is_some() {
            let look = &place.script.look;
            styled = styled.recipe(*kind, look.recipe(control, named.as_deref(), width));
        }
    }
    let mut framed = false;
    for (name, call) in &calls {
        if framed && name == "padding" {
            styled = styled.background(Color::TRANSPARENT);
        }
        framed = name == "frame" || (framed && name != "padding");
        styled = modify(styled, name, call);
    }
    styled.into_any()
}

fn fixed_width(calls: &[(String, Call)]) -> Option<f64> {
    let (_, call) = calls.iter().find(|(name, _)| name == "frame")?;
    let Value::Table(frame) = call.arg(1) else {
        return None;
    };
    field(&frame, "width", parse::length).ok().flatten()
}

fn plain(place: &Place, kind: &str, named: Option<String>, mut view: Dressed) -> Dressed {
    let look = place.script.look.clone();
    let kind = kind.to_owned();
    let read: Rc<dyn Fn() -> PlainStyle> = Rc::new(move || look.plain(&kind, named.as_deref()));
    let now = choscorui::Runtime::untracked(|| read());
    let live = |pick: fn(PlainStyle) -> Fill| {
        let read = read.clone();
        Live::Computed(Rc::new(move || pick(read())) as Rc<dyn Fn() -> Fill>)
    };
    if now.padding != (0.0, 0.0) {
        let (horizontal, vertical) = now.padding;
        view = view.padding(Edges::new(vertical, horizontal, vertical, horizontal));
    }
    if now.background.is_some() {
        view = view.background(live(|style| {
            style.background.unwrap_or(Fill::Color(Color::TRANSPARENT))
        }));
    }
    if let Some((_, width)) = now.border {
        view = view.border(
            live(|style| {
                let border = style.border.map(|(fill, _)| fill);
                border.unwrap_or(Fill::Color(Color::TRANSPARENT))
            }),
            width,
        );
    }
    if now.radius.is_some() {
        let read = read.clone();
        view = view.corner_radius(move || Corner::Points(read().radius.unwrap_or(0.0)));
    }
    if now.foreground.is_some() {
        view = view.foreground(live(|style| {
            style
                .foreground
                .unwrap_or(Fill::Role(choscorui::core::ColorRole::Foreground))
        }));
    }
    if now.font.is_some() {
        let read = read.clone();
        view = view.text_style(move || read().font.unwrap_or(TextPreset::Paragraph));
    }
    if now.weight.is_some() {
        let read = read.clone();
        view = view.font_weight(move || read().weight.unwrap_or(FontWeight::REGULAR));
    }
    if now.opacity.is_some() {
        view = view.opacity(move || read().opacity.unwrap_or(1.0));
    }
    view
}

fn growth(axis: &Value) -> Parsed<Frame> {
    let axis = if axis.is_nil() {
        None
    } else {
        Some(parse::axis(axis)?)
    };
    let mut frame = Frame::new();
    if axis != Some(Axis::Vertical) {
        frame = frame.max_width(f64::INFINITY);
    }
    if axis != Some(Axis::Horizontal) {
        frame = frame.max_height(f64::INFINITY);
    }
    Ok(frame)
}

fn modify(view: Dressed, name: &str, call: &Call) -> Dressed {
    let place = &call.place;
    match name {
        "padding" => match place.or_report(edges(&call.arg(1))) {
            Some(edges) => view.padding(edges),
            None => view,
        },
        "frame" => match place.or_report(frame(&call.arg(1))) {
            Some(frame) => view.frame(Live::Value(frame)),
            None => view,
        },
        "grow" => match place.or_report(growth(&call.arg(1))) {
            Some(frame) => view.frame(Live::Value(frame)),
            None => view,
        },
        "font" => view.text_style(call.live(TextPreset::Paragraph, parse::font)),
        "weight" => view.font_weight(call.live(FontWeight::REGULAR, parse::weight)),
        "foreground" => view.foreground(call.fill()),
        "background" => view.background(call.fill()),
        "border" => {
            let width = if call.given > 1 {
                place.or_report(parse::length(&call.arg(2)))
            } else {
                None
            };
            view.border(call.fill(), width.unwrap_or(1.0))
        }
        "radius" => view.corner_radius(call.live(0.0, parse::length).map(Corner::Points)),
        "opacity" => view.opacity(call.live(1.0, parse::length)),
        "hidden" => view.hidden(call.live(false, parse::boolean)),
        "disabled" => view.disabled(call.live(false, parse::boolean)),
        "tooltip" => view.tooltip(call.text()),
        "accessibilityLabel" => view.accessibility_label(call.live(String::new(), parse::text)),
        "focused" => match place.binding(&call.arg(1), parse::boolean, |value| value) {
            Some(focused) => view.focused(focused),
            None => view,
        },
        "onSubmit" => {
            let action = place.action(&call.arg(1));
            view.on_submit(move || action())
        }
        "shortcut" => {
            let keys = parse::text(&call.arg(1)).and_then(|text| parse::shortcut(&text));
            let action = place.action(&call.arg(2));
            match place.or_report(keys) {
                Some((key, modifiers)) => view.keyboard_shortcut(key, modifiers, move || action()),
                None => view,
            }
        }
        "dialog" => {
            let open = place.binding(&call.arg(2), parse::boolean, |value| value);
            let Value::Function(content) = call.arg(3) else {
                place.report("pass the content as a function that returns a view");
                return view;
            };
            let Some(open) = open else {
                return view;
            };
            let script = place.script.clone();
            view.dialog(open, call.text(), move || {
                build(&script, Phase::Build, &content, ())
            })
        }
        _ => view,
    }
}

fn edges(value: &Value) -> Parsed<Edges> {
    let Value::Table(table) = value else {
        return parse::length(value).map(Edges::all);
    };
    let known = [
        "top",
        "bottom",
        "leading",
        "trailing",
        "horizontal",
        "vertical",
    ];
    if let Some(problem) = check_fields("edge", table, &known).into_iter().next() {
        return Err(problem);
    }
    let side = |name, axis| -> Parsed<f64> {
        let own = field(table, name, parse::length)?;
        Ok(own.or(field(table, axis, parse::length)?).unwrap_or(0.0))
    };
    Ok(Edges::new(
        side("top", "vertical")?,
        side("leading", "horizontal")?,
        side("bottom", "vertical")?,
        side("trailing", "horizontal")?,
    ))
}

type SetSize = fn(Frame, f64) -> Frame;

fn frame(value: &Value) -> Parsed<Frame> {
    let Value::Table(table) = value else {
        return Err("expected a table, such as { width = 200 }".to_owned());
    };
    let known = [
        "width",
        "height",
        "minWidth",
        "minHeight",
        "maxWidth",
        "maxHeight",
        "alignment",
    ];
    if let Some(problem) = check_fields("option", table, &known).into_iter().next() {
        return Err(problem);
    }
    let mut frame = Frame::new();
    let sizes: [(&str, SetSize); 6] = [
        ("width", Frame::width),
        ("height", Frame::height),
        ("minWidth", Frame::min_width),
        ("minHeight", Frame::min_height),
        ("maxWidth", Frame::max_width),
        ("maxHeight", Frame::max_height),
    ];
    for (name, set) in sizes {
        if let Some(size) = field(table, name, parse::length)? {
            frame = set(frame, size);
        }
    }
    if let Some(alignment) = field(table, "alignment", parse::alignment)? {
        frame = frame.alignment(alignment);
    }
    Ok(frame)
}
