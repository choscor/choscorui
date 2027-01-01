use super::{Natives, invalid, luau};
use crate::fault::Fault;
use crate::modules::Module;
use mlua::{Lua, LuaString, Table, Value};
use serde_json::{Map, Number, Value as Json};

const MAX_DEPTH: usize = 128;
const MAX_EXACT: f64 = 9_007_199_254_740_992.0;

#[derive(Clone)]
pub(super) struct Marks {
    array: Table,
    object: Table,
}

#[derive(Clone, Copy)]
pub(super) enum Shape {
    Array,
    Object,
}

pub(super) fn module() -> Module {
    Module::new("json", include_str!("../../luau/json.luau"), |runtime| {
        let marks = Marks::shared(runtime.lua())?;
        let encoder = marks.clone();
        Ok(Natives::new(runtime, "json")?
            .value("null", Value::NULL)?
            .value("arrayMark", &marks.array)?
            .value("objectMark", &marks.object)?
            .function("decode", move |lua, text: LuaString| {
                let json = serde_json::from_slice(&text.as_bytes()).map_err(invalid)?;
                marks.decode(lua, json).map_err(luau)
            })?
            .function(
                "encode",
                move |_, (value, pretty): (Value, Option<bool>)| {
                    let json = encoder.encode(&value, 0)?;
                    if pretty.unwrap_or(false) {
                        serde_json::to_string_pretty(&json)
                    } else {
                        serde_json::to_string(&json)
                    }
                    .map_err(invalid)
                },
            )?
            .finish())
    })
}

fn mark(lua: &Lua) -> mlua::Result<Table> {
    let mark = lua.create_table()?;
    mark.set_readonly(true);
    Ok(mark)
}

impl Marks {
    pub(super) fn shared(lua: &Lua) -> mlua::Result<Self> {
        if let Some(marks) = lua.app_data_ref::<Self>() {
            return Ok(marks.clone());
        }
        let marks = Self {
            array: mark(lua)?,
            object: mark(lua)?,
        };
        lua.set_app_data(marks.clone());
        Ok(marks)
    }

    pub(super) fn shape(&self, table: &Table) -> Result<Option<Shape>, Fault> {
        match table.metatable() {
            None => Ok(None),
            Some(mark) if mark == self.array => Ok(Some(Shape::Array)),
            Some(mark) if mark == self.object => Ok(Some(Shape::Object)),
            Some(_) => Err(invalid("a table with a metatable is not plain data")),
        }
    }

    pub(super) fn apply(&self, table: &Table, shape: Shape) -> mlua::Result<()> {
        let mark = match shape {
            Shape::Array => &self.array,
            Shape::Object => &self.object,
        };
        table.set_metatable(Some(mark.clone()))
    }

    pub(super) fn decode(&self, lua: &Lua, json: Json) -> mlua::Result<Value> {
        Ok(match json {
            Json::Null => Value::NULL,
            Json::Bool(value) => Value::Boolean(value),
            Json::Number(value) => Value::Number(value.as_f64().unwrap_or(f64::NAN)),
            Json::String(text) => Value::String(lua.create_string(text)?),
            Json::Array(items) => {
                let table = lua.create_table_with_capacity(items.len(), 0)?;
                for (index, item) in items.into_iter().enumerate() {
                    table.raw_set(index + 1, self.decode(lua, item)?)?;
                }
                self.apply(&table, Shape::Array)?;
                Value::Table(table)
            }
            Json::Object(fields) => {
                let table = lua.create_table_with_capacity(0, fields.len())?;
                for (name, field) in fields {
                    table.raw_set(name, self.decode(lua, field)?)?;
                }
                self.apply(&table, Shape::Object)?;
                Value::Table(table)
            }
        })
    }

    pub(super) fn encode(&self, value: &Value, depth: usize) -> Result<Json, Fault> {
        if depth > MAX_DEPTH {
            return Err(invalid("the value contains itself or is nested too deeply"));
        }
        Ok(match value {
            value if value.is_null() => Json::Null,
            Value::Nil => Json::Null,
            Value::Boolean(value) => Json::Bool(*value),
            Value::Integer(value) => Json::Number((*value).into()),
            Value::Number(value) => Json::Number(number(*value)?),
            Value::String(text) => Json::String(super::utf8(text, "the text")?),
            Value::Table(table) => self.encode_table(table, depth)?,
            other => {
                return Err(invalid(format!(
                    "a {} cannot become JSON",
                    other.type_name()
                )));
            }
        })
    }

    fn encode_table(&self, table: &Table, depth: usize) -> Result<Json, Fault> {
        let length = table.raw_len();
        if length == 0 && table.is_empty() {
            let object = table.metatable().is_some_and(|mark| mark == self.object);
            return Ok(if object {
                Json::Object(Map::new())
            } else {
                Json::Array(Vec::new())
            });
        }
        if length > 0 {
            let mut items = Vec::with_capacity(length);
            for pair in table.pairs::<Value, Value>() {
                let (key, item) = pair.map_err(luau)?;
                let index = match key {
                    Value::Integer(index) => usize::try_from(index).ok(),
                    Value::Number(index) => Some(index as usize),
                    _ => None,
                };
                if index != Some(items.len() + 1) {
                    return Err(invalid(
                        "a table must have either a list without gaps or text keys",
                    ));
                }
                items.push(self.encode(&item, depth + 1)?);
            }
            return Ok(Json::Array(items));
        }
        let mut fields = Map::new();
        for pair in table.pairs::<Value, Value>() {
            let (key, field) = pair.map_err(luau)?;
            let Value::String(name) = key else {
                return Err(invalid(
                    "a table must have either a list without gaps or text keys",
                ));
            };
            fields.insert(
                super::utf8(&name, "a key")?,
                self.encode(&field, depth + 1)?,
            );
        }
        Ok(Json::Object(fields))
    }
}

fn number(value: f64) -> Result<Number, Fault> {
    if value.fract() == 0.0 && value.abs() <= MAX_EXACT {
        return Ok((value as i64).into());
    }
    Number::from_f64(value).ok_or_else(|| invalid(format!("{value} cannot become JSON")))
}
