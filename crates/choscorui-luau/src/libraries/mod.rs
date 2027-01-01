mod crypto;
mod datetime;
mod encoding;
mod errors;
mod json;
mod path;
mod regex;
mod task;
mod url;

use crate::fault::{Fault, Kind};
use crate::modules::Module;
use crate::runtime::Runtime;
use mlua::{Error, FromLua, FromLuaMulti, IntoLua, IntoLuaMulti, Lua, Table, Value};

pub(crate) fn all() -> Vec<Module> {
    vec![
        crypto::module(),
        datetime::module(),
        encoding::module(),
        errors::module(),
        json::module(),
        path::module(),
        regex::module(),
        task::module(),
        url::module(),
    ]
}

struct Natives<'a> {
    runtime: &'a Runtime,
    library: &'static str,
    table: Table,
}

impl<'a> Natives<'a> {
    fn new(runtime: &'a Runtime, library: &'static str) -> mlua::Result<Self> {
        Ok(Self {
            runtime,
            library,
            table: runtime.lua().create_table()?,
        })
    }

    fn function<A, R>(
        self,
        name: &str,
        call: impl Fn(&Lua, A) -> Result<R, Fault> + 'static,
    ) -> mlua::Result<Self>
    where
        A: FromLuaMulti,
        R: IntoLuaMulti,
    {
        let function = self
            .runtime
            .function(format!("{}.{name}", self.library), call)?;
        self.value(name, function)
    }

    fn waitable<A, F, T>(
        self,
        name: &str,
        begin: impl Fn(&Lua, A) -> Result<F, Fault> + 'static,
    ) -> mlua::Result<Self>
    where
        A: FromLuaMulti,
        F: Future<Output = Result<T, Fault>> + Send + 'static,
        T: IntoLuaMulti + Send + 'static,
    {
        let function = self
            .runtime
            .waitable(format!("{}.{name}", self.library), begin)?;
        self.value(name, function)
    }

    fn value(self, name: &str, value: impl IntoLua) -> mlua::Result<Self> {
        self.table.raw_set(name, value)?;
        Ok(self)
    }

    fn finish(self) -> Table {
        self.table
    }
}

struct Bytes(Vec<u8>);

impl FromLua for Bytes {
    fn from_lua(value: Value, _: &Lua) -> mlua::Result<Self> {
        match value {
            Value::String(text) => Ok(Self(text.as_bytes().to_vec())),
            Value::Buffer(buffer) => Ok(Self(buffer.to_vec())),
            other => Err(Error::runtime(format!(
                "expected a string or a buffer, got {}",
                other.type_name()
            ))),
        }
    }
}

fn invalid(problem: impl std::fmt::Display) -> Fault {
    Fault::new(Kind::Invalid, problem.to_string())
}

fn luau(error: Error) -> Fault {
    Fault::of(&error)
}

fn utf8(text: &mlua::LuaString, what: &str) -> Result<String, Fault> {
    text.to_str()
        .map(|text| text.to_owned())
        .map_err(|_| invalid(format!("{what} is not valid UTF-8")))
}
