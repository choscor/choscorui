use crate::node::Node;
use crate::parse::{self, Parsed, field};
use choscorui::compose::view::{AnyView, Chart, Command, Env, View};
use choscorui::controls::{ChartKind, ChartSeries, CommandItem, Shortcut, shortcut_text};
use choscorui_luau::mlua::{Function, Value};
use std::rc::Rc;

fn series(value: &Value) -> Parsed<ChartSeries> {
    let Value::Table(table) = value else {
        return Err("expected { label = ..., values = { ... } }".to_owned());
    };
    parse::only(table, &["label", "values"])?;
    let label = field(table, "label", parse::text)?.ok_or("the series needs a label")?;
    let values = field(table, "values", |values| parse::list(values, parse::number))?
        .ok_or("the series needs values")?;
    Ok(ChartSeries::new(label, values))
}

pub(crate) fn chart(node: &Node) -> Option<AnyView> {
    let kinds = [
        ("bar", ChartKind::Bar),
        ("line", ChartKind::Line),
        ("area", ChartKind::Area),
        ("pie", ChartKind::Pie),
        ("radar", ChartKind::Radar),
        ("radial", ChartKind::Radial),
    ];
    let place = node.place.part("kind");
    let kind = place.or_report(parse::name("kind", &node.get("kind"), &kinds))?;
    let categories =
        node.place
            .part("categories")
            .live(&node.get("categories"), Vec::new(), |value| {
                parse::list(value, parse::text)
            });
    let series = node
        .place
        .part("series")
        .live(&node.get("series"), Vec::new(), |value| {
            parse::list(value, series)
        });
    let on = |name| node.optional(name, parse::boolean) == Some(true);
    let (legend, axis, donut) = (on("legend"), on("valueAxis"), on("donut"));
    Some(
        Chart::new(
            node.label(),
            kind,
            move |_: &Env| categories.get(),
            move |_: &Env| series.get(),
        )
        .with(move |mut chart| {
            if legend {
                chart = chart.with_legend();
            }
            if axis {
                chart = chart.with_value_axis();
            }
            if donut {
                chart = chart.donut();
            }
            chart
        })
        .into_any(),
    )
}

type Entry = (CommandItem, Function);

fn entry(value: &Value) -> Parsed<Entry> {
    let Value::Table(table) = value else {
        return Err("expected { label = ..., action = ... }".to_owned());
    };
    let known = ["label", "action", "icon", "shortcut", "disabled"];
    parse::only(table, &known)?;
    let label = field(table, "label", parse::text)?.ok_or("the command needs a label")?;
    let run = field(table, "action", parse::function)?.ok_or("the command needs an action")?;
    let mut item = CommandItem::new(label);
    if let Some(icon) = field(table, "icon", parse::icon)? {
        item = item.with_icon(icon);
    }
    let shortcut = field(table, "shortcut", |value| {
        parse::shortcut(&parse::text(value)?)
    })?;
    if let Some((key, modifiers)) = shortcut {
        item = item.with_shortcut(shortcut_text(Shortcut { key, modifiers }));
    }
    if field(table, "disabled", parse::boolean)? == Some(true) {
        item = item.disabled();
    }
    Ok((item, run))
}

fn group(value: &Value) -> Parsed<(String, Vec<Entry>)> {
    let Value::Table(table) = value else {
        return Err("expected { title = ..., items = { ... } }".to_owned());
    };
    parse::only(table, &["title", "items"])?;
    let title = field(table, "title", parse::text)?.unwrap_or_default();
    let items = field(table, "items", |items| parse::list(items, entry))?.unwrap_or_default();
    Ok((title, items))
}

pub(crate) fn command_list(node: &Node) -> AnyView {
    let groups = node
        .place
        .part("groups")
        .live(&node.get("groups"), Rc::default(), |value| {
            parse::list(value, group).map(Rc::new)
        });
    let shown = groups.clone();
    let items = move |_: &Env| {
        let groups = shown.get();
        let parts = groups.iter().map(|(title, items)| {
            let items = items.iter().map(|(item, _)| item.clone()).collect();
            (title.clone(), items)
        });
        parts.collect()
    };
    let script = node.place.script.clone();
    let empty = node.optional("empty", parse::text).unwrap_or_default();
    Command::new(node.label(), node.placeholder(), items)
        .with(move |command| command.with_empty(empty.clone()))
        .on_item(move |index| {
            let groups = choscorui::Runtime::untracked(|| groups.get());
            let run = groups.iter().flat_map(|(_, items)| items).nth(index);
            if let Some((_, run)) = run {
                script.act(run, ());
            }
        })
        .into_any()
}
