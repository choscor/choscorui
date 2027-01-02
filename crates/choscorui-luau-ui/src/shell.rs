use crate::node::{Node, child};
use crate::parse::{self, Parsed, field};
use choscorui::compose::view::{
    AnyView, AvatarGroup, InputGroup, Live, NavigationMenu, NumericDisplay, Sidebar, StatusBar,
    View, WindowBar,
};
use choscorui::controls::{
    AddonAlign, Avatar, ControlSize, InputGroupAddon, NavigationLink, NumberBase, SheetSide,
    SidebarCollapse, SidebarItem, StatusSection,
};
use choscorui::core::Icon;
use choscorui_luau::mlua::{Function, Table, Value};

fn table(value: &Value) -> Parsed<&Table> {
    match value {
        Value::Table(table) => Ok(table),
        _ => Err("expected a table with named fields".to_owned()),
    }
}

fn words(table: &Table, name: &str) -> Parsed<String> {
    field(table, name, parse::text)?.ok_or_else(|| format!("the item needs a {name}"))
}

#[derive(Clone)]
struct Place {
    id: String,
    shown: SidebarItem,
}

type Group = (String, Vec<(Place, Vec<Place>)>);

fn place(value: &Value) -> Parsed<(Place, Vec<Place>)> {
    let table = table(value)?;
    parse::only(table, &["id", "label", "icon", "badge", "items"])?;
    let label = words(table, "label")?;
    let icon = field(table, "icon", parse::icon)?.unwrap_or(Icon::File);
    let mut shown = SidebarItem::new(label.clone(), icon);
    shown.badge = field(table, "badge", parse::text)?;
    let inner = |value: &Value| match place(value)? {
        (place, inner) if inner.is_empty() => Ok(place),
        _ => Err("an item below another item can have no items".to_owned()),
    };
    let children = field(table, "items", |value| parse::list(value, inner))?.unwrap_or_default();
    shown.children = children.iter().map(|child| child.shown.clone()).collect();
    let id = field(table, "id", parse::text)?.unwrap_or(label);
    Ok((Place { id, shown }, children))
}

fn group(value: &Value) -> Parsed<Group> {
    let table = table(value)?;
    parse::only(table, &["title", "items"])?;
    let items = field(table, "items", |value| parse::list(value, place))?;
    Ok((
        field(table, "title", parse::text)?.unwrap_or_default(),
        items.ok_or("the group needs items")?,
    ))
}

fn position(groups: &Live<Vec<Group>>, id: &str) -> Option<usize> {
    let groups = groups.get();
    let items = groups.iter().flat_map(|(_, items)| items);
    items
        .flat_map(|(item, children)| std::iter::once(item).chain(children))
        .position(|item| item.id == id)
}

fn id_at(groups: &Live<Vec<Group>>, index: usize) -> Option<String> {
    let groups = choscorui::Runtime::untracked(|| groups.get());
    let items = groups.iter().flat_map(|(_, items)| items);
    items
        .flat_map(|(item, children)| std::iter::once(item).chain(children))
        .nth(index)
        .map(|item| item.id.clone())
}

pub(crate) fn sidebar(node: &Node) -> Option<AnyView> {
    let groups = node
        .place
        .part("groups")
        .live(&node.get("groups"), Vec::new(), |value| {
            parse::list(value, group)
        });
    let (read, write) = (groups.clone(), groups.clone());
    let selected = node.state(
        move |value| match value {
            Value::Nil => Ok(None),
            value => Ok(position(&read, &parse::text(value)?)),
        },
        move |index: Option<usize>| index.and_then(|index| id_at(&write, index)),
    )?;
    let collapse = node
        .optional("collapse", |value| {
            let kinds = [
                ("hidden", SidebarCollapse::Offcanvas),
                ("icons", SidebarCollapse::Icon),
                ("never", SidebarCollapse::None),
            ];
            parse::name("collapse", value, &kinds)
        })
        .unwrap_or_default();
    let side = node
        .optional("side", |value| {
            let sides = [("left", SheetSide::Left), ("right", SheetSide::Right)];
            parse::name("side", value, &sides)
        })
        .unwrap_or(SheetSide::Left);
    let toggle = node.words_or("toggle", "choscorui.sidebar.toggle");
    let shown = move |_: &_| {
        let group = |(title, items): Group| {
            let items = items.into_iter().map(|(item, _)| item.shown).collect();
            (title, items)
        };
        groups.get().into_iter().map(group).collect::<Vec<_>>()
    };
    Some(
        Sidebar::new(node.label(), toggle, shown, selected)
            .with(move |bar| bar.with_collapse(collapse).with_side(side))
            .into_any(),
    )
}

#[derive(Clone)]
struct Section {
    title: String,
    links: Vec<NavigationLink>,
    runs: Vec<Function>,
}

fn section(value: &Value) -> Parsed<Section> {
    let parent = table(value)?;
    parse::only(parent, &["label", "action", "links"])?;
    let run = |table: &Table| {
        field(table, "action", parse::function)?
            .ok_or_else(|| "the item needs an action".to_owned())
    };
    let link = |value: &Value| {
        let table = table(value)?;
        parse::only(table, &["label", "text", "action"])?;
        let text = field(table, "text", parse::text)?.unwrap_or_default();
        Ok((
            NavigationLink::new(words(table, "label")?, text),
            run(table)?,
        ))
    };
    let links = field(parent, "links", |value| parse::list(value, link))?.unwrap_or_default();
    let (links, runs): (Vec<_>, Vec<_>) = links.into_iter().unzip();
    Ok(Section {
        title: words(parent, "label")?,
        runs: if links.is_empty() {
            vec![run(parent)?]
        } else {
            runs
        },
        links,
    })
}

pub(crate) fn navigation_menu(node: &Node) -> AnyView {
    let sections = node
        .place
        .part("items")
        .live(&node.get("items"), Vec::new(), |value| {
            parse::list(value, section)
        });
    let (chosen, script) = (sections.clone(), node.place.script.clone());
    let current = node.optional("current", parse::count);
    let shown = move |_: &_| {
        let sections = sections.get().into_iter();
        sections
            .map(|section| (section.title, section.links))
            .collect::<Vec<_>>()
    };
    NavigationMenu::new(node.label(), shown)
        .with(move |menu| match current {
            Some(current) => menu.with_current(current - 1),
            None => menu,
        })
        .on_item(move |index| {
            let sections = choscorui::Runtime::untracked(|| chosen.get());
            let mut runs = sections.iter().flat_map(|section| &section.runs);
            if let Some(run) = runs.nth(index) {
                script.act(run, ());
            }
        })
        .into_any()
}

fn status(value: &Value) -> Parsed<(String, f64)> {
    let table = table(value)?;
    parse::only(table, &["text", "width"])?;
    let width = field(table, "width", parse::length)?;
    Ok((words(table, "text")?, width.unwrap_or(120.0)))
}

pub(crate) fn status_bar(node: &Node) -> AnyView {
    let sections = node
        .live_option("sections", Vec::new(), |value| parse::list(value, status))
        .unwrap_or(Live::Value(Vec::new()));
    let shown = move |_: &_| {
        let sections = sections.get().into_iter().enumerate();
        sections
            .map(|(index, (text, width))| StatusSection {
                key: index.to_string(),
                text,
                width,
            })
            .collect::<Vec<_>>()
    };
    StatusBar::new(node.label(), shown).into_any()
}

#[derive(Clone)]
struct Addon {
    shown: InputGroupAddon,
    run: Option<Function>,
}

fn addon(value: &Value, align: AddonAlign) -> Parsed<Addon> {
    let Value::Table(table) = value else {
        let shown = InputGroupAddon::text(align, parse::text(value)?);
        return Ok(Addon { shown, run: None });
    };
    parse::only(table, &["label", "icon", "action"])?;
    let icon = field(table, "icon", parse::icon)?;
    let run = field(table, "action", parse::function)?;
    let shown = match (&run, icon) {
        (Some(_), icon) => {
            let size = if icon.is_some() {
                ControlSize::IconXs
            } else {
                ControlSize::Xs
            };
            InputGroupAddon::button(align, words(table, "label")?, icon, size)
        }
        (None, Some(icon)) => InputGroupAddon::icon(align, icon),
        (None, None) => InputGroupAddon::text(align, words(table, "label")?),
    };
    Ok(Addon { shown, run })
}

pub(crate) fn input_group(node: &Node) -> Option<AnyView> {
    let value = node.state(parse::text, |text| text)?;
    let side = |name, align| {
        node.optional(name, |value| parse::list(value, |item| addon(item, align)))
            .unwrap_or_default()
    };
    let mut addons = side("before", AddonAlign::InlineStart);
    addons.extend(side("after", AddonAlign::InlineEnd));
    let (shown, runs): (Vec<_>, Vec<_>) = addons
        .into_iter()
        .map(|addon| (addon.shown, addon.run))
        .unzip();
    let (hint, script) = (node.placeholder(), node.place.script.clone());
    Some(
        InputGroup::new(node.label(), shown, value)
            .with_env(move |group, env| group.with_placeholder(hint.get().resolve(env)))
            .on_item(move |index| {
                if let Some(Some(run)) = runs.get(index) {
                    script.act(run, ());
                }
            })
            .into_any(),
    )
}

fn person(value: &Value) -> Parsed<Avatar> {
    let Value::Table(table) = value else {
        return Ok(Avatar::new(parse::text(value)?, ""));
    };
    parse::only(table, &["name", "initials"])?;
    let initials = field(table, "initials", parse::text)?.unwrap_or_default();
    Ok(Avatar::new(words(table, "name")?, initials))
}

pub(crate) fn avatar_group(node: &Node) -> AnyView {
    let people = node
        .place
        .part("people")
        .live(&node.get("people"), Vec::new(), |value| {
            parse::list(value, person)
        });
    AvatarGroup::new(node.label(), move |_: &_| people.get()).into_any()
}

pub(crate) fn numeric_display(node: &Node) -> AnyView {
    let whole = |value: &Value| {
        let number = parse::number(value)?;
        if number.fract() != 0.0 || number.abs() > 9_007_199_254_740_992.0 {
            return Err(format!("expected a whole number, got {number}"));
        }
        Ok(number as i64)
    };
    let value = node.place.part("value").live(&node.get("value"), 0, whole);
    let bases = [
        ("decimal", NumberBase::Decimal),
        ("hexadecimal", NumberBase::Hexadecimal),
        ("octal", NumberBase::Octal),
        ("binary", NumberBase::Binary),
    ];
    let base = node
        .optional("base", |value| parse::name("base", value, &bases))
        .unwrap_or(NumberBase::Decimal);
    let digits = node.optional("digits", parse::count).unwrap_or(8);
    NumericDisplay::new(node.label(), digits, Live::Value(base), value).into_any()
}

pub(crate) fn window_bar(node: &Node) -> AnyView {
    let content = node.get("content");
    WindowBar::new(child(&node.place.script, &content, Some(&node.place))).into_any()
}
