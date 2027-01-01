use super::json::Marks;
use super::{Natives, invalid, luau};
use crate::fault::Fault;
use crate::modules::Module;
use mlua::Value;
use serde_json::{Number, Value as Json};
use toml::Value as Toml;

pub(super) fn module() -> Module {
    Module::new("toml", include_str!("../../luau/toml.luau"), |runtime| {
        let marks = Marks::shared(runtime.lua())?;
        let encoder = marks.clone();
        Ok(Natives::new(runtime, "toml")?
            .function("decode", move |lua, text: String| {
                let table: toml::Table = text.parse().map_err(invalid)?;
                marks.decode(lua, plain(Toml::Table(table))?).map_err(luau)
            })?
            .function("encode", move |_, value: Value| {
                match encoder.encode(&value, 0)? {
                    table @ Json::Object(_) => toml::to_string(&table).map_err(invalid),
                    _ => Err(invalid("a TOML document must be a table with text keys")),
                }
            })?
            .finish())
    })
}

fn plain(value: Toml) -> Result<Json, Fault> {
    Ok(match value {
        Toml::String(text) => Json::String(text),
        Toml::Integer(value) => Json::Number(value.into()),
        Toml::Float(value) => Number::from_f64(value)
            .map(Json::Number)
            .ok_or_else(|| invalid("the number is not finite"))?,
        Toml::Boolean(value) => Json::Bool(value),
        Toml::Datetime(value) => Json::String(value.to_string()),
        Toml::Array(items) => Json::Array(items.into_iter().map(plain).collect::<Result<_, _>>()?),
        Toml::Table(fields) => Json::Object(
            fields
                .into_iter()
                .map(|(name, field)| Ok((name, plain(field)?)))
                .collect::<Result<_, Fault>>()?,
        ),
    })
}
