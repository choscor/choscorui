use crate::node::{Node, build};
use crate::parse::{self, Parsed};
use crate::script::Phase;
use choscorui::compose::view::{
    AnyView, Binding, Combobox, Dynamic, Env, HorizontalAlignment, Live, RadioGroup, Select, Tabs,
    Toggle, ToggleGroup, VStack, View,
};
use choscorui::controls::{ListEntry, ToggleItem};
use choscorui::core::Icon;
use choscorui_luau::mlua::Value;

pub(crate) type Names = Live<Vec<String>>;

pub(crate) fn names(node: &Node, prop: &str) -> Option<Names> {
    if node.get(prop).is_nil() {
        node.place.report("pass the choices as a list of text");
        return None;
    }
    let place = node.place.part(prop);
    Some(place.live(&node.get(prop), Vec::new(), |value| {
        parse::list(value, parse::text)
    }))
}

fn position(names: &Names, value: &Value) -> Parsed<Option<usize>> {
    if value.is_nil() {
        return Ok(None);
    }
    let text = parse::text(value)?;
    Ok(names.get().iter().position(|name| *name == text))
}

fn name_at(names: &Names, index: usize) -> Option<String> {
    choscorui::Runtime::untracked(|| names.get().get(index).cloned())
}

fn optional(node: &Node, names: &Names) -> Option<Binding<Option<usize>>> {
    let (read, write) = (names.clone(), names.clone());
    node.state(
        move |value| position(&read, value),
        move |index: Option<usize>| index.and_then(|index| name_at(&write, index)),
    )
}

fn required(node: &Node, names: &Names) -> Option<Binding<usize>> {
    let (read, write) = (names.clone(), names.clone());
    node.state(
        move |value| {
            position(&read, value)?
                .ok_or_else(|| "the state must hold one of the choices".to_owned())
        },
        move |index: usize| name_at(&write, index),
    )
}

pub(crate) fn several(node: &Node, names: &Names) -> Option<Binding<Vec<usize>>> {
    let (read, write) = (names.clone(), names.clone());
    node.state(
        move |value| {
            let chosen = parse::list(value, |item| position(&read, item))?;
            Ok(chosen.into_iter().flatten().collect())
        },
        move |indices: Vec<usize>| {
            indices
                .into_iter()
                .filter_map(|index| name_at(&write, index))
                .collect::<Vec<_>>()
        },
    )
}

pub(crate) fn listed(names: &Names) -> impl Fn(&Env) -> Vec<String> + 'static + use<> {
    let names = names.clone();
    move |_| names.get()
}

pub(crate) fn picker(node: &Node) -> Option<AnyView> {
    let names = names(node, "choices")?;
    let selection = optional(node, &names)?;
    let entries = move |_: &Env| names.get().into_iter().map(ListEntry::option).collect();
    let mut picker = Select::new(node.label(), entries, selection);
    if let Some(text) = node.optional("placeholder", parse::text) {
        picker = picker.with(move |picker| picker.with_placeholder(text.clone()));
    }
    Some(picker.into_any())
}

pub(crate) fn radio_group(node: &Node) -> Option<AnyView> {
    let names = names(node, "choices")?;
    let selection = required(node, &names)?;
    Some(RadioGroup::new(node.label(), listed(&names), selection).into_any())
}

pub(crate) fn tabs(node: &Node) -> Option<AnyView> {
    let names = names(node, "choices")?;
    let selection = required(node, &names)?;
    let tabs = Tabs::new(node.label(), listed(&names), selection);
    if node.get("content").is_nil() {
        return Some(tabs.into_any());
    }
    let content = node.function("content")?;
    let script = node.place.script.clone();
    let page = Dynamic::new(move || {
        let shown = name_at(&names, selection.get());
        build(&script, Phase::Build, &content, shown)
    });
    Some(
        VStack::new((tabs, page))
            .alignment(HorizontalAlignment::Fill)
            .into_any(),
    )
}

pub(crate) fn combo_box(node: &Node) -> Option<AnyView> {
    let names = names(node, "choices")?;
    let items = listed(&names);
    let combo = if node.optional("custom", parse::boolean) == Some(true) {
        Combobox::editable(node.label(), items, node.state(parse::text, |text| text)?)
    } else {
        Combobox::new(node.label(), items, optional(node, &names)?)
    };
    Some(combo.placeholder(node.placeholder()).into_any())
}

pub(crate) fn toggle_button(node: &Node) -> Option<AnyView> {
    let mut toggle = Toggle::new(node.label(), node.state(parse::boolean, |on| on)?);
    if let Some(icon) = node.optional("icon", parse::icon) {
        toggle = toggle.with(move |toggle| toggle.with_icon(icon));
    }
    Some(toggle.into_any())
}

pub(crate) fn toggle_group(node: &Node) -> Option<AnyView> {
    let names = names(node, "choices")?;
    let icons: Vec<Icon> = node
        .optional("icons", |value| parse::list(value, parse::icon))
        .unwrap_or_default();
    let shown = names.clone();
    let items = move |_: &Env| -> Vec<ToggleItem> {
        let names = shown.get().into_iter().enumerate();
        names
            .map(|(index, name)| match icons.get(index) {
                Some(icon) => ToggleItem::new(name).with_icon(*icon),
                None => ToggleItem::new(name),
            })
            .collect()
    };
    let label = node.label();
    let group = if node.optional("multiple", parse::boolean) == Some(true) {
        ToggleGroup::multiple(label, items, several(node, &names)?)
    } else {
        ToggleGroup::single(label, items, optional(node, &names)?)
    };
    Some(group.into_any())
}
