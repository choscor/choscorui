use super::json::Marks;
use super::{Natives, invalid, luau};
use crate::modules::Module;
use mlua::Value;

pub(super) fn module() -> Module {
    Module::new("yaml", include_str!("../../luau/yaml.luau"), |runtime| {
        let marks = Marks::shared(runtime.lua())?;
        let encoder = marks.clone();
        Ok(Natives::new(runtime, "yaml")?
            .function("decode", move |lua, text: String| {
                let value = serde_yaml_ng::from_str(&text).map_err(invalid)?;
                marks.decode(lua, value).map_err(luau)
            })?
            .function("encode", move |_, value: Value| {
                serde_yaml_ng::to_string(&encoder.encode(&value, 0)?).map_err(invalid)
            })?
            .finish())
    })
}
