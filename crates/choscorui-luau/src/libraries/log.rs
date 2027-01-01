use super::json::Marks;
use super::{Natives, invalid};
use crate::modules::Module;
use mlua::Value;
use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Level {
    Debug,
    Info,
    Warning,
    Error,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub level: Level,
    pub message: String,
    pub fields: Option<String>,
    pub time: SystemTime,
}

impl fmt::Display for Record {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let level = match self.level {
            Level::Debug => "debug",
            Level::Info => "info",
            Level::Warning => "warning",
            Level::Error => "error",
        };
        let milliseconds = self
            .time
            .duration_since(UNIX_EPOCH)
            .map_or(0, |age| age.as_millis());
        let time = i64::try_from(milliseconds)
            .ok()
            .and_then(|time| jiff::Timestamp::from_millisecond(time).ok())
            .unwrap_or_default();
        write!(f, "{time} {level} {}", self.message.escape_debug())?;
        match &self.fields {
            Some(fields) => write!(f, " {fields}"),
            None => Ok(()),
        }
    }
}

pub(super) fn module() -> Module {
    Module::new("log", include_str!("../../luau/log.luau"), |runtime| {
        let on_log = runtime.on_log();
        let marks = Marks::shared(runtime.lua())?;
        Ok(Natives::new(runtime, "log")?
            .function(
                "write",
                move |_, (level, message, fields): (String, String, Value)| {
                    let level = match level.as_str() {
                        "debug" => Level::Debug,
                        "info" => Level::Info,
                        "warning" => Level::Warning,
                        "error" => Level::Error,
                        other => return Err(invalid(format!("no level is named {other:?}"))),
                    };
                    let fields = match fields {
                        Value::Nil => None,
                        fields => Some(marks.encode(&fields, 0)?.to_string()),
                    };
                    on_log(&Record {
                        level,
                        message,
                        fields,
                        time: SystemTime::now(),
                    });
                    Ok(())
                },
            )?
            .finish())
    })
}
