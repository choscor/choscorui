use crate::problem::{Problem, Severity};
use choscorui::core::{Log, LogLevel, LogRecord, LogValue};
use choscorui_luau::{Field, Level, Record};
use std::cell::RefCell;

enum State {
    Waiting(Vec<LogRecord>),
    Open(Log),
}

pub(crate) struct Logs(RefCell<State>);

impl Logs {
    pub fn new(log: Option<Log>) -> Self {
        Self(RefCell::new(
            log.map_or_else(|| State::Waiting(Vec::new()), State::Open),
        ))
    }

    pub fn write(&self, record: &Record) {
        self.send(converted(record));
    }

    pub fn write_problem(&self, problem: &Problem) {
        let level = match problem.severity {
            Severity::Warning => LogLevel::Warn,
            Severity::Error => LogLevel::Error,
        };
        self.send(LogRecord::new(level, "choscorui.luau", problem.to_string()));
    }

    fn send(&self, record: LogRecord) {
        match &mut *self.0.borrow_mut() {
            State::Waiting(early) => early.push(record),
            State::Open(log) => log.write(&record),
        }
    }

    pub fn open(&self, log: Log) {
        if let State::Waiting(early) = &*self.0.borrow() {
            for record in early {
                log.write(record);
            }
        }
        self.0.replace(State::Open(log));
    }
}

fn converted(record: &Record) -> LogRecord {
    let level = match record.level {
        Level::Trace => LogLevel::Trace,
        Level::Debug => LogLevel::Debug,
        Level::Info => LogLevel::Info,
        Level::Warn => LogLevel::Warn,
        Level::Error => LogLevel::Error,
    };
    let mut converted = LogRecord::new(level, &record.target, &record.message);
    converted.time = record.time;
    for (name, field) in &record.fields {
        let value = match field {
            Field::Boolean(value) => LogValue::Bool(*value),
            Field::Number(value) => LogValue::Number(*value),
            Field::Text(text) => LogValue::Text(text.clone()),
        };
        converted = converted.field(name, value);
    }
    converted
}
