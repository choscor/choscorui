use crate::parse::kind_of;
use crate::problem::{Problem, Site};
use crate::script::{Phase, Script, site_of};
use choscorui::compose::view::{Env, Storage};
use choscorui::core::{SettingValue, is_valid_setting_key};
use choscorui_luau::mlua::{self, Function, Lua, Table, Value};
use std::cell::{OnceCell, RefCell};
use std::rc::Rc;

struct Waiting {
    key: String,
    kind: String,
    site: Site,
    receive: Function,
}

#[derive(Default)]
pub(crate) struct Settings {
    storage: OnceCell<Storage>,
    waiting: RefCell<Vec<Waiting>>,
}

fn stored_key(key: &str) -> String {
    format!("app.{key}")
}

fn read(lua: &Lua, setting: SettingValue) -> mlua::Result<Value> {
    Ok(match setting {
        SettingValue::Bool(on) => Value::Boolean(on),
        SettingValue::Integer(number) => Value::Number(number as f64),
        SettingValue::Float(number) => Value::Number(number),
        SettingValue::Text(text) => Value::String(lua.create_string(text)?),
        SettingValue::List(_) | SettingValue::Rect(_) => Value::Nil,
    })
}

fn write(value: &Value) -> Result<SettingValue, String> {
    Ok(match value {
        Value::Boolean(on) => SettingValue::Bool(*on),
        Value::Integer(number) => SettingValue::Float(*number as f64),
        Value::Number(number) if number.is_finite() => SettingValue::Float(*number),
        Value::String(text) => SettingValue::Text(
            text.to_str()
                .map_err(|_| "the text is not UTF-8".to_owned())?
                .to_owned(),
        ),
        value => return Err(format!("a {} cannot be stored", kind_of(value))),
    })
}

impl Settings {
    pub fn attach(script: &Script, env: &Env) {
        let settings = &script.settings;
        let Some(storage) = env.storage().cloned() else {
            return;
        };
        if settings.storage.set(storage).is_err() {
            return;
        }
        for waiting in settings.waiting.take() {
            let value = settings.value(script, &waiting.key, &waiting.kind, &waiting.site);
            if let Err(problem) = script.call(Phase::Action, &waiting.receive, value) {
                script.report(problem);
            }
        }
    }

    fn value(&self, script: &Script, key: &str, kind: &str, site: &Site) -> Value {
        let setting = self.storage.get().and_then(|storage| storage.get(key));
        let value = setting.and_then(|setting| script.with_lua(|lua| read(lua, setting)));
        match value {
            Some(value) if kind_of(&value) == kind => value,
            Some(value) => {
                script.report(Problem::warning(
                    site,
                    format!(
                        "the stored value is a {}, and the default is a {kind}; using the default",
                        kind_of(&value)
                    ),
                ));
                Value::Nil
            }
            None => Value::Nil,
        }
    }

    fn save(&self, key: &str, value: &Value) -> Result<(), String> {
        let storage = self
            .storage
            .get()
            .ok_or("the app has no window yet; change a stored state in an action")?;
        storage
            .set(&stored_key(key), write(value)?)
            .map_err(|error| error.to_string())
    }
}

pub(crate) fn native(script: &Rc<Script>, lua: &Lua) -> mlua::Result<Table> {
    let table = lua.create_table()?;
    let reading = script.clone();
    table.raw_set(
        "read",
        lua.create_function(
            move |_, (key, kind, site, receive): (String, String, Table, Function)| {
                let stored = stored_key(&key);
                if !is_valid_setting_key(&stored) {
                    return Ok((
                        Value::Nil,
                        Some("a key has only letters, digits, and the characters . _ - /"),
                    ));
                }
                let site = site_of(&site);
                let settings = &reading.settings;
                if settings.storage.get().is_some() {
                    let value = settings.value(&reading, &stored, &kind, &site);
                    return Ok((value, None));
                }
                settings.waiting.borrow_mut().push(Waiting {
                    key: stored,
                    kind,
                    site,
                    receive,
                });
                Ok((Value::Nil, None))
            },
        )?,
    )?;
    let writing = script.clone();
    table.raw_set(
        "save",
        lua.create_function(move |_, (key, value): (String, Value)| {
            Ok(writing.settings.save(&key, &value).err())
        })?,
    )?;
    Ok(table)
}
