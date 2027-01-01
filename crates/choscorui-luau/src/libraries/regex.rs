use super::{Natives, invalid, luau};
use crate::modules::Module;
use mlua::{Lua, Table, UserData, UserDataRef};
use regex::{Captures, Regex, RegexBuilder};

struct Pattern(Regex);

impl UserData for Pattern {}

pub(super) fn module() -> Module {
    Module::new("regex", include_str!("../../luau/regex.luau"), |runtime| {
        Ok(Natives::new(runtime, "regex")?
            .function(
                "compile",
                |_, (source, ignore_case, multi_line, dot_all): (String, bool, bool, bool)| {
                    RegexBuilder::new(&source)
                        .case_insensitive(ignore_case)
                        .multi_line(multi_line)
                        .dot_matches_new_line(dot_all)
                        .build()
                        .map(Pattern)
                        .map_err(invalid)
                },
            )?
            .function(
                "matches",
                |_, (pattern, text): (UserDataRef<Pattern>, String)| Ok(pattern.0.is_match(&text)),
            )?
            .function(
                "find",
                |lua, (pattern, text): (UserDataRef<Pattern>, String)| {
                    pattern
                        .0
                        .captures(&text)
                        .map(|captures| describe(lua, &pattern.0, &captures))
                        .transpose()
                        .map_err(luau)
                },
            )?
            .function(
                "findAll",
                |lua, (pattern, text): (UserDataRef<Pattern>, String)| {
                    pattern
                        .0
                        .captures_iter(&text)
                        .map(|captures| describe(lua, &pattern.0, &captures))
                        .collect::<mlua::Result<Vec<Table>>>()
                        .map_err(luau)
                },
            )?
            .function(
                "replace",
                |_, (pattern, text, replacement): (UserDataRef<Pattern>, String, String)| {
                    Ok(pattern
                        .0
                        .replace_all(&text, replacement.as_str())
                        .into_owned())
                },
            )?
            .function(
                "split",
                |_, (pattern, text): (UserDataRef<Pattern>, String)| {
                    Ok(pattern
                        .0
                        .split(&text)
                        .map(str::to_owned)
                        .collect::<Vec<_>>())
                },
            )?
            .function("escape", |_, text: String| Ok(regex::escape(&text)))?
            .finish())
    })
}

fn describe(lua: &Lua, pattern: &Regex, captures: &Captures<'_>) -> mlua::Result<Table> {
    let found = lua.create_table()?;
    if let Some(whole) = captures.get(0) {
        found.raw_set("text", whole.as_str())?;
        found.raw_set("first", whole.start() + 1)?;
        found.raw_set("last", whole.end())?;
    }
    let groups = lua.create_table()?;
    for (index, name) in pattern.capture_names().enumerate().skip(1) {
        if let Some(group) = captures.get(index) {
            groups.raw_set(index, group.as_str())?;
            if let Some(name) = name {
                groups.raw_set(name, group.as_str())?;
            }
        }
    }
    found.raw_set("groups", groups)?;
    Ok(found)
}
