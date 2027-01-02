use crate::live::Place;
use crate::parse::{self, Parsed, check_fields, field, kind_of};
use crate::script::Phase;
use choscorui::compose::view::{Env, MenuChoice};
use choscorui::core::{Key, MenuRole};
use choscorui_luau::mlua::{Table, Value};

const ROLES: [(&str, MenuRole); 17] = [
    ("about", MenuRole::About),
    ("services", MenuRole::Services),
    ("hide", MenuRole::Hide),
    ("hideOthers", MenuRole::HideOthers),
    ("showAll", MenuRole::ShowAll),
    ("quit", MenuRole::Quit),
    ("undo", MenuRole::Undo),
    ("redo", MenuRole::Redo),
    ("cut", MenuRole::Cut),
    ("copy", MenuRole::Copy),
    ("paste", MenuRole::Paste),
    ("selectAll", MenuRole::SelectAll),
    ("closeWindow", MenuRole::CloseWindow),
    ("minimize", MenuRole::Minimize),
    ("zoom", MenuRole::Zoom),
    ("fullScreen", MenuRole::FullScreen),
    ("bringAllToFront", MenuRole::BringAllToFront),
];

const KNOWN: [&str; 8] = [
    "label",
    "action",
    "icon",
    "shortcut",
    "checked",
    "disabled",
    "destructive",
    "items",
];

pub(crate) fn items(place: &Place, value: Value) -> impl Fn(&Env) -> Vec<MenuChoice> + 'static {
    let place = place.clone();
    move |_| {
        let list = match &value {
            Value::Function(list) => match place.script.call(Phase::Live, list, ()) {
                Ok(list) => list,
                Err(problem) => {
                    place.script.report(problem);
                    return Vec::new();
                }
            },
            value => value.clone(),
        };
        place.or_report(choices(&place, &list)).unwrap_or_default()
    }
}

pub(crate) fn check(place: &Place, value: &Value) {
    if !matches!(value, Value::Function(_)) {
        place.or_report(choices(place, value));
    }
}

fn choices(place: &Place, value: &Value) -> Parsed<Vec<MenuChoice>> {
    let Value::Table(table) = value else {
        return Err(format!(
            "expected a list of menu items, got a {}",
            kind_of(value)
        ));
    };
    table
        .sequence_values::<Value>()
        .flatten()
        .map(|item| match item {
            Value::Table(item) => choice(place, &item),
            Value::String(text) if text == "divider" => Ok(MenuChoice::separator()),
            item => Err(format!(
                "expected an item such as {{ label = \"Copy\", action = copy }} or \"divider\", got a {}",
                kind_of(&item)
            )),
        })
        .collect()
}

fn choice(place: &Place, item: &Table) -> Parsed<MenuChoice> {
    if let Some(role) = field(item, "role", |value| parse::name("role", value, &ROLES))? {
        parse::only(item, &["role"])?;
        return Ok(MenuChoice::role(role));
    }
    if let Some(problem) = check_fields("item option", item, &KNOWN).into_iter().next() {
        return Err(problem);
    }
    let label = field(item, "label", parse::text)?.ok_or("a menu item needs a label")?;
    let given = |name: &str| item.raw_get::<Value>(name).unwrap_or(Value::Nil);
    if let Value::Table(_) = given("items") {
        return Ok(MenuChoice::submenu(label, choices(place, &given("items"))?));
    }
    let mut choice = match (given("checked"), given("action")) {
        (Value::Nil, Value::Nil) => MenuChoice::label(label),
        (Value::Nil, action) => {
            let action = place.part(&label).action(&action);
            MenuChoice::action(label, move || action())
        }
        (checked, _) => {
            let checked = place
                .part(&label)
                .binding(&checked, false, parse::boolean, |value| value)
                .ok_or("checked must be a state that holds true or false")?;
            MenuChoice::checkbox(label, checked)
        }
    };
    if let Some(icon) = field(item, "icon", parse::icon)? {
        choice = choice.icon(icon);
    }
    if let Some(keys) = field(item, "shortcut", |value| {
        parse::text(value).and_then(|text| parse::shortcut(&text))
    })? {
        let (Key::Character(key), modifiers) = keys else {
            return Err("a menu shortcut needs a letter or a digit, such as \"cmd+c\"".to_owned());
        };
        choice = choice.keyboard_shortcut(key, modifiers);
    }
    if field(item, "destructive", parse::boolean)? == Some(true) {
        choice = choice.destructive();
    }
    match given("disabled") {
        Value::Nil => {}
        disabled => {
            let live = place
                .part("disabled")
                .live(&disabled, false, parse::boolean);
            choice = choice.disabled(live);
        }
    }
    Ok(choice)
}
