mod archive;
mod crypto;
mod csv;
mod datetime;
mod encoding;
mod errors;
mod fs;
mod http;
mod instance;
mod json;
mod log;
mod network;
mod os;
mod path;
mod process;
mod regex;
mod secrets;
mod shortcuts;
mod socket;
mod sqlite;
mod startup;
mod task;
mod toml;
mod updater;
mod url;
mod watch;
mod websocket;
mod worker;
mod yaml;

use crate::fault::{Fault, Kind};
use crate::modules::Module;
use crate::permissions::Permissions;
use crate::runtime::Runtime;
use mlua::{Error, FromLua, FromLuaMulti, IntoLua, IntoLuaMulti, Lua, Table, Value};

pub(crate) fn all() -> Vec<Module> {
    vec![
        archive::module(),
        crypto::module(),
        csv::module(),
        datetime::module(),
        encoding::module(),
        errors::module(),
        fs::module(),
        http::module(),
        instance::module(),
        json::module(),
        log::module(),
        os::module(),
        path::module(),
        process::module(),
        regex::module(),
        secrets::module(),
        shortcuts::module(),
        socket::module(),
        sqlite::module(),
        startup::module(),
        task::module(),
        toml::module(),
        updater::module(),
        url::module(),
        watch::module(),
        websocket::module(),
        worker::module(),
        yaml::module(),
    ]
}

pub use datetime::today;
pub use log::{Field, Level, Record};
pub(crate) use os::AppFolders;
pub(crate) use path::normalize;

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

    fn files<A, T>(
        self,
        name: &str,
        work: impl Fn(&Permissions, A) -> Result<T, Fault> + Copy + Send + 'static,
    ) -> mlua::Result<Self>
    where
        A: FromLuaMulti + Send + 'static,
        T: IntoLuaMulti + Send + 'static,
    {
        let permissions = self.runtime.permissions();
        self.waitable(name, move |_, args: A| {
            let permissions = permissions.clone();
            Ok(blocking(move || work(&permissions, args)))
        })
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

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Fault> + Send + 'static,
) -> Result<T, Fault> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| Fault::new(Kind::System, error.to_string()))?
}

fn random_name() -> std::io::Result<String> {
    let mut bytes = [0; 8];
    getrandom::fill(&mut bytes).map_err(std::io::Error::other)?;
    Ok(format!(".{}.tmp", encoding::hex(&bytes)))
}

fn program_path() -> std::io::Result<std::path::PathBuf> {
    match app_image() {
        Some(image) => Ok(image),
        None => std::env::current_exe(),
    }
}

fn app_image() -> Option<std::path::PathBuf> {
    std::env::var_os("APPIMAGE")
        .map(std::path::PathBuf::from)
        .filter(|_| cfg!(target_os = "linux"))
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
