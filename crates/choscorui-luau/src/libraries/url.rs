use super::{Natives, invalid, luau};
use crate::fault::Fault;
use crate::modules::Module;
use mlua::{Lua, Table, Value};
use std::collections::BTreeMap;
use url::Url;

pub(super) fn module() -> Module {
    Module::new("url", include_str!("../../luau/url.luau"), |runtime| {
        Ok(Natives::new(runtime, "url")?
            .function("parse", |lua, text: String| {
                describe(lua, &parse(&text)?).map_err(luau)
            })?
            .function("join", |_, (base, relative): (String, String)| {
                parse(&base)?
                    .join(&relative)
                    .map(String::from)
                    .map_err(invalid)
            })?
            .function(
                "withQuery",
                |_, (text, parameters): (String, BTreeMap<String, Value>)| {
                    let mut url = parse(&text)?;
                    for (name, value) in &parameters {
                        let value = match value {
                            Value::Table(_) | Value::Function(_) => None,
                            value => value.to_string().ok(),
                        }
                        .ok_or_else(|| {
                            invalid(format!("{name} must be text, a number, or a boolean"))
                        })?;
                        url.query_pairs_mut().append_pair(name, &value);
                    }
                    Ok(String::from(url))
                },
            )?
            .finish())
    })
}

fn parse(text: &str) -> Result<Url, Fault> {
    Url::parse(text).map_err(|problem| invalid(format!("{text:?} is not a URL: {problem}")))
}

fn describe(lua: &Lua, url: &Url) -> mlua::Result<Table> {
    let parts = lua.create_table()?;
    parts.raw_set("scheme", url.scheme())?;
    parts.raw_set("username", url.username())?;
    parts.raw_set("password", url.password())?;
    parts.raw_set("host", url.host_str())?;
    parts.raw_set("port", url.port_or_known_default())?;
    parts.raw_set("path", url.path())?;
    parts.raw_set("fragment", url.fragment())?;
    let mut query: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (name, value) in url.query_pairs() {
        query
            .entry(name.into_owned())
            .or_default()
            .push(value.into_owned());
    }
    parts.raw_set("query", query)?;
    parts.set_readonly(true);
    Ok(parts)
}
