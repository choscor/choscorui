use crate::modifiers::Call;
use crate::node::{Dressed, Node, build};
use crate::parse::{self, Parsed, field};
use crate::script::Phase;
use choscorui::compose::view::{AnyView, FirstThatFits, Grid, GridItem, SizeReader, View, ViewExt};
use choscorui::core::Size;
use choscorui_luau::mlua::{self, IntoLua, Lua, Value};

const TRACKS: [(&str, GridItem); 2] = [
    (
        "fill",
        GridItem::Flexible {
            min: 0.0,
            max: f64::INFINITY,
        },
    ),
    ("fit", GridItem::Fit),
];

pub(crate) struct Extent(pub Size);

impl IntoLua for Extent {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        let table = lua.create_table_with_capacity(0, 2)?;
        table.raw_set("width", self.0.width)?;
        table.raw_set("height", self.0.height)?;
        Ok(Value::Table(table))
    }
}

fn extent(value: &Value) -> Parsed<Size> {
    let Value::Table(table) = value else {
        return Err("expected a table with a width and a height".to_owned());
    };
    let side = |name| field(table, name, parse::length).map(Option::unwrap_or_default);
    Ok(Size::new(side("width")?, side("height")?))
}

fn track(value: &Value) -> Parsed<GridItem> {
    match value {
        Value::String(_) => parse::name("column", value, &TRACKS),
        Value::Table(table) => {
            parse::only(table, &["min", "max"])?;
            let min = field(table, "min", parse::length)?.unwrap_or(0.0);
            let max = field(table, "max", parse::length)?.unwrap_or(f64::INFINITY);
            if min > max {
                return Err(format!("min ({min}) must be at most max ({max})"));
            }
            Ok(GridItem::Flexible { min, max })
        }
        width => parse::length(width).map(GridItem::Fixed),
    }
}

fn columns(value: &Value) -> Parsed<Vec<GridItem>> {
    match value {
        Value::Table(_) => parse::list(value, track),
        count => parse::count(count).map(|count| vec![TRACKS[0].1; count]),
    }
}

pub(crate) fn grid(node: &Node) -> Option<AnyView> {
    let place = node.place.part("columns");
    let columns = place.or_report(columns(&node.get("columns")))?;
    let mut grid = Grid::new(columns, node.children());
    if let Some(spacing) = node.optional("spacing", parse::length) {
        grid = grid.spacing(spacing);
    }
    Some(grid.into_any())
}

pub(crate) fn first_that_fits(node: &Node) -> AnyView {
    let choices = FirstThatFits::new(node.children());
    match node.optional("axis", parse::axis) {
        Some(axis) => choices.along(axis).into_any(),
        None => choices.into_any(),
    }
}

pub(crate) fn size_reader(node: &Node) -> Option<AnyView> {
    let size = node
        .place
        .binding(&node.get("size"), Default::default(), extent, Extent)?;
    let content = node.function("content")?;
    let script = node.place.script.clone();
    Some(
        SizeReader::new(move |_| build(&script, Phase::Build, &content, ()))
            .on_size(move |now| size.set(now))
            .into_any(),
    )
}

fn spans(call: &Call) -> Option<(usize, usize)> {
    let columns = call.value(1, parse::count)?;
    let rows = match call.arg(2) {
        Value::Nil => 1,
        _ => call.value(2, parse::count)?,
    };
    Some((columns, rows))
}

fn order(value: &Value) -> Parsed<i32> {
    let order = parse::number(value)?;
    if order.fract() != 0.0 || order.abs() > f64::from(i32::MAX) {
        return Err(format!("expected a whole number, got {order}"));
    }
    Ok(order as i32)
}

pub(crate) fn modify(view: Dressed, name: &str, call: &Call) -> Result<Dressed, Dressed> {
    let place = &call.place;
    Ok(match name {
        "span" => match spans(call) {
            Some((columns, rows)) => view.grid_span(columns, rows),
            None => view,
        },
        "zIndex" => match call.value(1, order) {
            Some(order) => view.z_index(order),
            None => view,
        },
        "onSize" => {
            let action = place.handler::<Extent>(&call.arg(1));
            view.on_size(move |size| action(Extent(size)))
        }
        "onAppear" => {
            let action = place.action(&call.arg(1));
            view.on_appear(move || action())
        }
        "onDisappear" => {
            let action = place.action(&call.arg(1));
            view.on_disappear(move || action())
        }
        "allowsInput" => view.allows_hit_testing(call.live(true, parse::boolean)),
        "combined" => view.accessibility_combine(),
        "keepTogether" => view.keep_together(),
        _ => return Err(view),
    })
}
