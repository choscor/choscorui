use crate::choices::{listed, names, several};
use crate::node::Node;
use crate::parse::{self, Parsed, field};
use choscorui::ControlKind;
use choscorui::compose::view::{
    Accordion, Alert, AnyView, Avatar, Badge, Breadcrumb, Carousel, Configured, EmptyState, Kbd,
    Live, Skeleton, View,
};
use choscorui::controls::{
    AlertVariant, BadgeVariant, ButtonVariant, ControlValue, Orientation, Pagination, Shortcut,
    shortcut_text,
};
use choscorui_luau::mlua::Value;

pub(crate) fn badge(node: &Node) -> AnyView {
    let mut badge = Badge::new(node.label());
    if let Some(icon) = node.optional("icon", parse::icon) {
        badge = badge.with(move |badge| badge.with_icon(icon));
    }
    if let Some(action) = node.handler::<()>("action") {
        badge = badge
            .with(|badge| badge.with_variant(BadgeVariant::Link).as_link())
            .on_item(move |_| action(()));
    }
    badge.into_any()
}

pub(crate) fn avatar(node: &Node) -> AnyView {
    let initials = node.optional("initials", parse::text).unwrap_or_default();
    Avatar::new(node.label(), initials).into_any()
}

pub(crate) fn keys(node: &Node) -> Option<AnyView> {
    let keys = node.optional("keys", |value| {
        let (key, modifiers) = parse::shortcut(&parse::text(value)?)?;
        Ok(shortcut_text(Shortcut { key, modifiers }))
    })?;
    Some(Kbd::new(keys).into_any())
}

pub(crate) fn skeleton(node: &Node) -> AnyView {
    let side = |name, usual| node.optional(name, parse::length).unwrap_or(usual);
    let (width, height) = (side("width", 120.0), side("height", 16.0));
    let circle = node.optional("circle", parse::boolean) == Some(true);
    Skeleton::new(node.label(), width, height)
        .with(move |skeleton| if circle { skeleton.circle() } else { skeleton })
        .into_any()
}

fn actions(node: &Node) -> Vec<(String, choscorui_luau::mlua::Function)> {
    let action = |value: &Value| {
        let Value::Table(table) = value else {
            return Err("expected a list of { label = ..., action = ... }".to_owned());
        };
        parse::only(table, &["label", "action"])?;
        let label = field(table, "label", parse::text)?.ok_or("the action needs a label")?;
        let run = field(table, "action", parse::function)?.ok_or("the action needs a function")?;
        Ok((label, run))
    };
    node.optional("actions", |value| parse::list(value, action))
        .unwrap_or_default()
}

pub(crate) fn alert(node: &Node) -> AnyView {
    let kinds = [
        ("normal", AlertVariant::Default),
        ("error", AlertVariant::Destructive),
    ];
    let kind = node
        .optional("kind", |value| parse::name("kind", value, &kinds))
        .unwrap_or_default();
    let icon = node.optional("icon", parse::icon);
    let (labels, runs): (Vec<_>, Vec<_>) = actions(node).into_iter().unzip();
    let script = node.place.script.clone();
    Alert::new(node.label(), node.words("text"))
        .with(move |alert| {
            let alert = alert.with_variant(kind);
            let alert = match icon {
                Some(icon) => alert.with_icon(icon),
                None => alert,
            };
            labels.iter().fold(alert, |alert, label| {
                alert.with_action(label.clone(), ButtonVariant::Outline)
            })
        })
        .on_item(move |index| {
            if let Some(run) = runs.get(index) {
                script.act(run, ());
            }
        })
        .into_any()
}

pub(crate) fn empty_state(node: &Node) -> AnyView {
    let icon = node.optional("icon", parse::icon);
    let (labels, runs): (Vec<_>, Vec<_>) = actions(node).into_iter().unzip();
    let script = node.place.script.clone();
    EmptyState::new(node.label(), node.words("text"))
        .with(move |empty| {
            let empty = match icon {
                Some(icon) => empty.with_icon(icon),
                None => empty,
            };
            labels.iter().fold(empty, |empty, label| {
                empty.with_action(label.clone(), ButtonVariant::Outline)
            })
        })
        .on_item(move |index| {
            if let Some(run) = runs.get(index) {
                script.act(run, ());
            }
        })
        .into_any()
}

pub(crate) fn breadcrumb(node: &Node) -> Option<AnyView> {
    let names = names(node, "choices")?;
    let open = node.handler::<usize>("action");
    let crumbs = Breadcrumb::new(node.label(), listed(&names));
    Some(match open {
        Some(open) => crumbs.on_item(move |index| open(index + 1)).into_any(),
        None => crumbs.into_any(),
    })
}

fn counted(value: &Value) -> Parsed<usize> {
    parse::count(value).map(|count| count - 1)
}

pub(crate) fn pagination(node: &Node) -> Option<AnyView> {
    let pages = node
        .place
        .part("pages")
        .live(&node.get("pages"), 1, parse::count);
    let page = node.state(counted, |index| index + 1)?;
    let (name, previous, next) = (
        node.label(),
        node.words_or("previous", "choscorui.page.previous"),
        node.words_or("next", "choscorui.page.next"),
    );
    Some(
        Configured::custom(ControlKind::Pagination, move |env| {
            let text =
                |words: &Live<choscorui::compose::view::TextContent>| words.get().resolve(env);
            Pagination::new(text(&name), text(&previous), text(&next), pages.get(), 0)
        })
        .bind(
            page,
            |index| ControlValue::Index(Some(index)),
            |value| match value {
                ControlValue::Index(index) => *index,
                _ => None,
            },
        )
        .into_any(),
    )
}

pub(crate) fn carousel(node: &Node) -> Option<AnyView> {
    let slides = names(node, "choices")?;
    let current = node.state(counted, |index| index + 1)?;
    let shown = node.optional("perView", parse::count).unwrap_or(1);
    let vertical = node.optional("vertical", parse::boolean) == Some(true);
    let (previous, next) = (
        node.words_or("previous", "choscorui.page.previous"),
        node.words_or("next", "choscorui.page.next"),
    );
    Some(
        Carousel::new(node.label(), previous, next, listed(&slides), current)
            .with(move |carousel| {
                let carousel = carousel.with_per_view(shown);
                if vertical {
                    carousel.with_orientation(Orientation::Vertical)
                } else {
                    carousel
                }
            })
            .into_any(),
    )
}

pub(crate) fn accordion(node: &Node) -> Option<AnyView> {
    let item = |value: &Value| {
        let Value::Table(table) = value else {
            return Err("expected a table with a title and a text".to_owned());
        };
        let words = |name: &str| {
            field(table, name, parse::text)?.ok_or_else(|| format!("the item needs a {name}"))
        };
        Ok((words("title")?, words("text")?))
    };
    let items = node
        .place
        .part("items")
        .live(&node.get("items"), Vec::new(), move |value| {
            parse::list(value, item)
        });
    let titles = items
        .clone()
        .map(|items| items.into_iter().map(|(title, _)| title).collect());
    let open = several(node, &titles)?;
    let multiple = node.optional("multiple", parse::boolean) == Some(true);
    Some(
        Accordion::new(
            node.label(),
            move |_: &choscorui::compose::view::Env| items.get(),
            open,
        )
        .with(move |accordion| {
            if multiple {
                accordion.multiple()
            } else {
                accordion
            }
        })
        .into_any(),
    )
}
