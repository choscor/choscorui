use crate::drawing::unit;
use crate::gestures::Event;
use crate::modifiers::Call;
use crate::motion::animation;
use crate::node::Dressed;
use crate::parse::{self, Parsed};
use crate::rows::RowKey;
use crate::script::{Phase, Script};
use choscorui::compose::view::with_animation_then;
use choscorui::controls::ShortcutModifiers;
use choscorui::core::{AnnouncementPriority, Key, SemanticRole};
use choscorui_luau::mlua::{self, Function, Lua, Table, Value};
use std::rc::Rc;

const ROLES: [(&str, SemanticRole); 20] = [
    ("group", SemanticRole::Group),
    ("button", SemanticRole::Button),
    ("checkbox", SemanticRole::Checkbox),
    ("toggle", SemanticRole::Switch),
    ("link", SemanticRole::Link),
    ("image", SemanticRole::Image),
    ("text", SemanticRole::StaticText),
    ("textField", SemanticRole::TextField),
    ("slider", SemanticRole::Slider),
    ("progress", SemanticRole::ProgressIndicator),
    ("list", SemanticRole::List),
    ("listItem", SemanticRole::ListItem),
    ("table", SemanticRole::Table),
    ("row", SemanticRole::Row),
    ("cell", SemanticRole::Cell),
    ("tab", SemanticRole::Tab),
    ("tabList", SemanticRole::TabList),
    ("toolbar", SemanticRole::Toolbar),
    ("statusBar", SemanticRole::StatusBar),
    ("dialog", SemanticRole::Dialog),
];

fn key(value: &Value) -> Parsed<Key> {
    let (key, modifiers) = parse::shortcut(&parse::text(value)?)?;
    if modifiers == ShortcutModifiers::default() {
        Ok(key)
    } else {
        Err("expected one key without modifiers; use :shortcut for a combination".to_owned())
    }
}

pub(crate) fn modify(view: Dressed, name: &str, call: &Call) -> Result<Dressed, Dressed> {
    let place = &call.place;
    Ok(match name {
        "onKey" => {
            let action = place.action(&call.arg(2));
            match call.value(1, key) {
                Some(key) => view.on_key_press(key, move || action()),
                None => view,
            }
        }
        "focusable" => match call.arg(1) {
            Value::Nil => view.focusable(true),
            _ => view.focusable(call.value(1, parse::boolean) == Some(true)),
        },
        "accessibilityRole" => match call.value(1, |value| parse::name("role", value, &ROLES)) {
            Some(role) => view.accessibility_role(role),
            None => view,
        },
        "accessibilityBusy" => view.accessibility_busy(call.flag()),
        "matched" => match call.value(1, RowKey::parse) {
            Some(id) => view.matched_geometry(id),
            None => view,
        },
        "onPointerMove" => {
            let action = place.handler::<Option<Event>>(&call.arg(1));
            view.on_pointer_move(move |at| action(at.map(Event::at)))
        }
        "anchor" => match call.value(1, unit) {
            Some(anchor) => view.transform_anchor(anchor),
            None => view,
        },
        "fixedSize" => view.fixed_size(),
        "dragsWindow" => view.window_drag_area(),
        _ => return Err(view),
    })
}

pub(crate) fn native(script: &Rc<Script>, lua: &Lua) -> mlua::Result<Table> {
    let table = lua.create_table()?;
    let moving = script.clone();
    table.raw_set(
        "animate",
        lua.create_function(
            move |_, (how, change, done): (Value, Function, Option<Function>)| {
                let how = match animation(&how) {
                    Ok(how) => how,
                    Err(problem) => return Ok(Some(problem)),
                };
                let finished = moving.clone();
                let changed = with_animation_then(
                    how,
                    || moving.call(Phase::Action, &change, ()),
                    move || {
                        if let Some(done) = &done {
                            finished.act(done, ());
                        }
                    },
                );
                if let Err(problem) = changed {
                    moving.report(problem);
                }
                Ok(None)
            },
        )?,
    )?;
    let speaking = script.clone();
    table.raw_set(
        "announce",
        lua.create_function(move |_, (text, urgent): (String, Option<bool>)| {
            let priority = if urgent == Some(true) {
                AnnouncementPriority::High
            } else {
                AnnouncementPriority::Medium
            };
            Ok(match speaking.windows.env() {
                Some(env) => {
                    env.announcer().announce(text, priority);
                    None
                }
                None => Some("the app has no window yet; call this in an action"),
            })
        })?,
    )?;
    Ok(table)
}
