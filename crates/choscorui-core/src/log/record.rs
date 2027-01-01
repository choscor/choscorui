use crate::CivilDate;
use std::fmt::{self, Write};
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

const SECONDS_PER_DAY: u64 = 86_400;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum LogLevel {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
}

impl LogLevel {
    pub const ALL: [Self; 5] = [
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

impl FromStr for LogLevel {
    type Err = ();

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|level| level.name().eq_ignore_ascii_case(name.trim()))
            .ok_or(())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum LogValue {
    Text(String),
    Integer(i64),
    Number(f64),
    Bool(bool),
}

impl From<&str> for LogValue {
    fn from(value: &str) -> Self {
        Self::Text(value.to_owned())
    }
}

impl From<String> for LogValue {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}

impl From<i64> for LogValue {
    fn from(value: i64) -> Self {
        Self::Integer(value)
    }
}

impl From<u32> for LogValue {
    fn from(value: u32) -> Self {
        Self::Integer(value.into())
    }
}

impl From<usize> for LogValue {
    fn from(value: usize) -> Self {
        Self::Integer(i64::try_from(value).unwrap_or(i64::MAX))
    }
}

impl From<u64> for LogValue {
    fn from(value: u64) -> Self {
        Self::Integer(i64::try_from(value).unwrap_or(i64::MAX))
    }
}

impl From<f64> for LogValue {
    fn from(value: f64) -> Self {
        Self::Number(value)
    }
}

impl From<bool> for LogValue {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

impl fmt::Display for LogValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Text(value) => write!(f, "{value:?}"),
            Self::Integer(value) => write!(f, "{value}"),
            Self::Number(value) => write!(f, "{value}"),
            Self::Bool(value) => write!(f, "{value}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LogRecord {
    pub time: SystemTime,
    pub level: LogLevel,
    pub target: String,
    pub message: String,
    pub fields: Vec<(String, LogValue)>,
}

impl LogRecord {
    pub fn new(level: LogLevel, target: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            time: SystemTime::now(),
            level,
            target: target.into(),
            message: message.into(),
            fields: Vec::new(),
        }
    }

    #[must_use]
    pub fn field(mut self, name: impl Into<String>, value: impl Into<LogValue>) -> Self {
        self.fields.push((name.into(), value.into()));
        self
    }

    pub fn value(&self, name: &str) -> Option<&LogValue> {
        self.fields
            .iter()
            .find(|(field, _)| field == name)
            .map(|(_, value)| value)
    }

    pub fn to_json(&self, run: &str) -> String {
        let mut line = String::from("{\"time\":");
        push_text(&mut line, &timestamp(self.time));
        line.push_str(",\"level\":");
        push_text(&mut line, self.level.name());
        line.push_str(",\"target\":");
        push_text(&mut line, &self.target);
        line.push_str(",\"message\":");
        push_text(&mut line, &self.message);
        line.push_str(",\"run\":");
        push_text(&mut line, run);
        if !self.fields.is_empty() {
            line.push_str(",\"fields\":{");
            for (index, (name, value)) in self.fields.iter().enumerate() {
                if index > 0 {
                    line.push(',');
                }
                push_text(&mut line, name);
                line.push(':');
                push_value(&mut line, value);
            }
            line.push('}');
        }
        line.push('}');
        line
    }
}

impl fmt::Display for LogRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}: {}", self.level.name(), self.target, self.message)?;
        for (name, value) in &self.fields {
            write!(f, " {name}={value}")?;
        }
        Ok(())
    }
}

fn push_value(line: &mut String, value: &LogValue) {
    match value {
        LogValue::Text(text) => push_text(line, text),
        LogValue::Number(number) if !number.is_finite() => line.push_str("null"),
        LogValue::Number(_) | LogValue::Integer(_) | LogValue::Bool(_) => {
            let _ = write!(line, "{value}");
        }
    }
}

fn push_text(line: &mut String, text: &str) {
    line.push('"');
    for c in text.chars() {
        match c {
            '"' => line.push_str("\\\""),
            '\\' => line.push_str("\\\\"),
            '\n' => line.push_str("\\n"),
            '\r' => line.push_str("\\r"),
            '\t' => line.push_str("\\t"),
            c if c < ' ' => {
                let _ = write!(line, "\\u{:04x}", u32::from(c));
            }
            c => line.push(c),
        }
    }
    line.push('"');
}

fn timestamp(time: SystemTime) -> String {
    let since = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    let seconds = since.as_secs();
    let date = i64::try_from(seconds / SECONDS_PER_DAY)
        .ok()
        .and_then(|days| CivilDate::from_days_since_epoch(days).ok())
        .map_or_else(|| "1970-01-01".to_owned(), CivilDate::iso);
    let of_day = seconds % SECONDS_PER_DAY;
    format!(
        "{date}T{:02}:{:02}:{:02}.{:03}Z",
        of_day / 3600,
        of_day / 60 % 60,
        of_day % 60,
        since.subsec_millis()
    )
}
