use super::{Natives, invalid, luau};
use crate::failure::Failure;
use crate::fault::Fault;
use crate::modules::Module;
use mlua::{Lua, Table, Value};
use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Level {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
}

impl Level {
    const ALL: [Self; 5] = [
        Self::Trace,
        Self::Debug,
        Self::Info,
        Self::Warn,
        Self::Error,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Trace => "trace",
            Self::Debug => "debug",
            Self::Info => "info",
            Self::Warn => "warn",
            Self::Error => "error",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Field {
    Boolean(bool),
    Number(f64),
    Text(String),
}

impl fmt::Display for Field {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Boolean(value) => write!(f, "{value}"),
            Self::Number(value) => write!(f, "{value}"),
            Self::Text(value) => write!(f, "{value:?}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub level: Level,
    pub target: String,
    pub message: String,
    pub fields: Vec<(String, Field)>,
    pub time: SystemTime,
}

impl fmt::Display for Record {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let milliseconds = self
            .time
            .duration_since(UNIX_EPOCH)
            .map_or(0, |age| age.as_millis());
        let time = i64::try_from(milliseconds)
            .ok()
            .and_then(|time| jiff::Timestamp::from_millisecond(time).ok())
            .unwrap_or_default();
        write!(
            f,
            "{time} {} {} {}",
            self.level.name(),
            self.target,
            self.message.escape_debug()
        )?;
        self.fields
            .iter()
            .try_for_each(|(name, field)| write!(f, " {}={field}", name.escape_debug()))
    }
}

pub(super) fn module() -> Module {
    Module::new("log", include_str!("../../luau/log.luau"), |runtime| {
        let on_log = runtime.on_log();
        Ok(Natives::new(runtime, "log")?
            .function(
                "write",
                move |lua, (level, message, fields): (String, String, Option<Table>)| {
                    let level = Level::ALL
                        .into_iter()
                        .find(|known| known.name() == level)
                        .ok_or_else(|| invalid(format!("no level is named {level:?}")))?;
                    on_log(&Record {
                        level,
                        target: target(lua),
                        message,
                        fields: read(fields)?,
                        time: SystemTime::now(),
                    });
                    Ok(())
                },
            )?
            .finish())
    })
}

fn target(lua: &Lua) -> String {
    Failure::here(lua, invalid("log")).file.map_or_else(
        || "luau".to_owned(),
        |file| format!("luau.{}", file.trim_end_matches(".luau").replace('/', ".")),
    )
}

fn read(fields: Option<Table>) -> Result<Vec<(String, Field)>, Fault> {
    let mut read = Vec::new();
    for pair in fields.iter().flat_map(Table::pairs::<Value, Value>) {
        let (name, field) = pair.map_err(luau)?;
        let Value::String(name) = name else {
            return Err(invalid("each field needs a text name"));
        };
        let field = match field {
            Value::Boolean(value) => Field::Boolean(value),
            Value::Integer(value) => Field::Number(value as f64),
            Value::Number(value) if value.is_finite() => Field::Number(value),
            Value::String(text) => Field::Text(text.to_string_lossy()),
            _ => {
                return Err(invalid(format!(
                    "the field {} must be text, a finite number, or a boolean",
                    name.to_string_lossy()
                )));
            }
        };
        read.push((name.to_string_lossy(), field));
    }
    read.sort_by(|(left, _), (right, _)| left.cmp(right));
    Ok(read)
}
