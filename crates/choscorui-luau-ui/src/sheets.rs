use crate::modifiers::Call;
use crate::node::{Dressed, Node, build};
use crate::parse::{self, Parsed, field};
use crate::script::Phase;
use choscorui::compose::view::{
    AnyView, Binding, Searchable, SheetStop, SidePanel, TextContent, View, ViewExt,
};
use choscorui::controls::SheetSide;
use choscorui_luau::mlua::{Function, Table, Value};
use std::rc::Rc;

const SIDES: [(&str, SheetSide); 4] = [
    ("right", SheetSide::Right),
    ("left", SheetSide::Left),
    ("top", SheetSide::Top),
    ("bottom", SheetSide::Bottom),
];

#[derive(Default)]
struct Options {
    side: Option<SheetSide>,
    stops: Vec<SheetStop>,
    stop: Value,
}

fn stop(value: &Value) -> Parsed<SheetStop> {
    let size = parse::length(value)?;
    if size == 0.0 {
        return Err(
            "a stop is a part of the window, up to 1, or a length of more than 1".to_owned(),
        );
    }
    Ok(if size <= 1.0 {
        SheetStop::Fraction(size)
    } else {
        SheetStop::Points(size)
    })
}

fn options(value: &Value) -> Parsed<Options> {
    let table: &Table = match value {
        Value::Nil => return Ok(Options::default()),
        Value::Table(table) => table,
        other => return Err(format!("expected a table, got a {}", parse::kind_of(other))),
    };
    parse::only(table, &["side", "stops", "stop"])?;
    let stops = field(table, "stops", |value| parse::list(value, stop))?;
    Ok(Options {
        side: field(table, "side", |value| parse::name("side", value, &SIDES))?,
        stops: stops.unwrap_or_default(),
        stop: table.raw_get("stop").unwrap_or(Value::Nil),
    })
}

fn place_of_stop(value: &Value) -> Parsed<usize> {
    parse::count(value).map(|position| position - 1)
}

fn shown(call: &Call, open: usize) -> Option<(Binding<bool>, Function)> {
    let Value::Function(content) = call.arg(open + 1) else {
        call.place
            .report("pass the content as a function that returns a view");
        return None;
    };
    let open = call
        .place
        .binding(&call.arg(open), false, parse::boolean, |value| value)?;
    Some((open, content))
}

pub(crate) fn dialog(view: Dressed, call: &Call) -> Dressed {
    let Some((open, content)) = shown(call, 2) else {
        return view;
    };
    let script = call.place.script.clone();
    view.dialog(open, call.text(), move || {
        build(&script, Phase::Build, &content, ())
    })
}

pub(crate) fn popover(view: Dressed, call: &Call) -> Dressed {
    let Some((open, content)) = shown(call, 1) else {
        return view;
    };
    let script = call.place.script.clone();
    view.popover(open, move || build(&script, Phase::Build, &content, ()))
}

pub(crate) fn hover_card(view: Dressed, call: &Call) -> Dressed {
    let Some(content) = call.value(1, parse::function) else {
        return view;
    };
    let script = call.place.script.clone();
    view.hover_card(move || build(&script, Phase::Build, &content, ()))
}

pub(crate) fn sheet(view: Dressed, call: &Call, drawer: bool) -> Dressed {
    let (Some((open, content)), Some(options)) = (shown(call, 2), call.value(4, options)) else {
        return view;
    };
    let stop = match &options.stop {
        Value::Nil => None,
        state => call
            .place
            .part("stop")
            .binding(state, 0, place_of_stop, |stop| stop + 1),
    };
    let side = options.side.unwrap_or(if options.stops.is_empty() {
        SheetSide::Right
    } else {
        SheetSide::Bottom
    });
    let stops: Rc<[SheetStop]> = options.stops.into();
    let script = call.place.script.clone();
    let content = move || {
        let view = build(&script, Phase::Build, &content, ());
        if stops.is_empty() {
            view.into_any()
        } else {
            Resting(view.into_any(), stops.clone(), stop).into_any()
        }
    };
    if drawer {
        view.drawer(open, side, call.text(), content)
    } else {
        view.sheet(open, side, call.text(), content)
    }
}

struct Resting(AnyView, Rc<[SheetStop]>, Option<Binding<usize>>);

impl View for Resting {
    fn mount(self, cx: &mut choscorui::compose::view::Cx) {
        let Self(view, stops, stop) = self;
        let stop = stop.unwrap_or_else(|| cx.state(0_usize).binding());
        view.sheet_stops(&stops, stop).mount(cx);
    }
}

pub(crate) fn side_panel(node: &Node) -> Option<AnyView> {
    let open = node
        .place
        .binding(&node.get("open"), false, parse::boolean, |on| on)?;
    let panel = node.function("panel")?;
    let script = node.place.script.clone();
    let view = SidePanel::new(node.content(), open, move || {
        build(&script, Phase::Build, &panel, ())
    });
    Some(match node.optional("width", parse::length) {
        Some(width) => view.width(width).into_any(),
        None => view.into_any(),
    })
}

pub(crate) fn searchable(node: &Node) -> Option<AnyView> {
    let query = node
        .place
        .binding(&node.get("query"), String::new(), parse::text, |text| text)?;
    let name = node
        .place
        .live(&node.get("label"), String::new(), parse::text)
        .map(TextContent::from);
    Some(Searchable::new(name, query, node.content()).into_any())
}
