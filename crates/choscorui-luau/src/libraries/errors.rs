use super::{Natives, invalid, luau};
use crate::fault::{Fault, Kind};
use crate::modules::Module;
use mlua::{LuaString, Value};

pub(super) fn module() -> Module {
    Module::new(
        "errors",
        include_str!("../../luau/errors.luau"),
        |runtime| {
            let (new, from) = (runtime.faults(), runtime.faults());
            Ok(Natives::new(runtime, "errors")?
                .function(
                    "new",
                    move |lua, (kind, message): (LuaString, LuaString)| {
                        let kind = Kind::from_name(&kind.as_bytes()).ok_or_else(|| {
                            invalid(format!("no kind is named {:?}", kind.to_string_lossy()))
                        })?;
                        new.value(lua, &Fault::new(kind, message.to_string_lossy()))
                            .map_err(luau)
                    },
                )?
                .function("from", move |lua, caught: Value| {
                    from.value(lua, &Fault::of_value(&caught)).map_err(luau)
                })?
                .finish())
        },
    )
}
