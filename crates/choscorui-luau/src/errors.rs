use crate::fault::{Fault, Kind};
use crate::modules::Module;
use mlua::{LuaString, Value};

pub(crate) fn module() -> Module {
    Module::new("errors", include_str!("../luau/errors.luau"), |runtime| {
        let native = runtime.lua().create_table()?;
        let faults = runtime.faults();
        native.raw_set(
            "new",
            runtime.function("errors.new", {
                let faults = faults.clone();
                move |lua, (kind, message): (LuaString, LuaString)| {
                    let kind = Kind::from_name(&kind.as_bytes()).ok_or_else(|| {
                        let name = kind.to_string_lossy();
                        Fault::new(
                            Kind::Invalid,
                            format!("errors.new: no kind is named {name:?}"),
                        )
                    })?;
                    faults
                        .value(lua, &Fault::new(kind, message.to_string_lossy()))
                        .map_err(|error| Fault::of(&error))
                }
            })?,
        )?;
        native.raw_set(
            "from",
            runtime.function("errors.from", move |lua, caught: Value| {
                faults
                    .value(lua, &Fault::of_value(&caught))
                    .map_err(|error| Fault::of(&error))
            })?,
        )?;
        Ok(native)
    })
}
