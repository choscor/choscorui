use crate::parse::{self, Parsed, field, kind_of};
use crate::script::Script;
use choscorui::controls::{ControlMessage, Toast, ToastId, ToastVariant, Toasts};
use choscorui_luau::mlua::{self, Function, Lua, Table, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

const KINDS: [(&str, ToastVariant); 6] = [
    ("normal", ToastVariant::Default),
    ("success", ToastVariant::Success),
    ("info", ToastVariant::Info),
    ("warning", ToastVariant::Warning),
    ("error", ToastVariant::Error),
    ("loading", ToastVariant::Loading),
];

#[derive(Default)]
pub(crate) struct Notices {
    pub queue: Toasts,
    actions: RefCell<HashMap<u64, Function>>,
}

fn duration(value: &Value) -> Parsed<Option<f64>> {
    match value {
        Value::Boolean(false) => Ok(None),
        value => parse::length(value).map(Some),
    }
}

fn action(value: &Value) -> Parsed<(String, Function)> {
    let Value::Table(table) = value else {
        return Err("expected { label = ..., run = ... }".to_owned());
    };
    parse::only(table, &["label", "run"])?;
    Ok((
        field(table, "label", parse::text)?.ok_or("the action needs a label")?,
        field(table, "run", parse::function)?.ok_or("the action needs a function to run")?,
    ))
}

fn toast(value: &Value) -> Parsed<(Toast, Option<Function>)> {
    let Value::Table(table) = value else {
        return Err(format!("expected a table, got a {}", kind_of(value)));
    };
    parse::only(table, &["title", "text", "kind", "action", "duration"])?;
    let title = field(table, "title", parse::text)?.ok_or("the toast needs a title")?;
    let mut toast = Toast::new(title);
    if let Some(text) = field(table, "text", parse::text)? {
        toast = toast.with_description(text);
    }
    if let Some(kind) = field(table, "kind", |value| parse::name("kind", value, &KINDS))? {
        toast = toast.with_variant(kind);
    }
    if let Some(duration) = field(table, "duration", duration)? {
        toast = toast.with_duration(duration);
    }
    let action = field(table, "action", action)?;
    Ok(match action {
        Some((label, run)) => (toast.with_action(label), Some(run)),
        None => (toast, None),
    })
}

impl Notices {
    fn show(&self, value: &Value, earlier: Option<u64>) -> Parsed<u64> {
        let (toast, run) = toast(value)?;
        let id = match earlier {
            Some(id) => {
                self.queue.update(ToastId(id), toast);
                id
            }
            None => self.queue.push(toast).0,
        };
        let mut actions = self.actions.borrow_mut();
        match run {
            Some(run) => actions.insert(id, run),
            None => actions.remove(&id),
        };
        Ok(id)
    }

    pub fn answered(&self, script: &Script, message: &ControlMessage) {
        let (id, pressed) = match message {
            ControlMessage::ItemActivated(id) => (*id, true),
            ControlMessage::ItemDismissed(id) => (*id, false),
            _ => return,
        };
        let run = self.actions.borrow_mut().remove(&(id as u64));
        if let Some(run) = run.filter(|_| pressed) {
            script.act(&run, ());
        }
    }
}

pub(crate) fn native(notices: &Rc<Notices>, lua: &Lua) -> mlua::Result<Table> {
    let table = lua.create_table()?;
    let showing = notices.clone();
    table.raw_set(
        "show",
        lua.create_function(move |_, (value, earlier): (Value, Option<u64>)| {
            Ok(match showing.show(&value, earlier) {
                Ok(id) => (Some(id), None),
                Err(problem) => (None, Some(problem)),
            })
        })?,
    )?;
    let hiding = notices.clone();
    table.raw_set(
        "dismiss",
        lua.create_function(move |_, id: u64| {
            hiding.queue.dismiss(ToastId(id));
            Ok(())
        })?,
    )?;
    Ok(table)
}
