use crate::fault::{Fault, Kind};
use mlua::{Error, Lua, Value};
use std::fmt;

const MAX_FRAMES: usize = 64;
const TRACEBACK: &str = "\nstack traceback:\n";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Failure {
    pub kind: Kind,
    pub message: String,
    pub file: Option<String>,
    pub line: Option<usize>,
    pub traceback: String,
}

impl Failure {
    pub(crate) fn without_source(fault: Fault) -> Self {
        Self {
            kind: fault.kind,
            message: fault.message,
            file: None,
            line: None,
            traceback: String::new(),
        }
    }

    pub fn from_error(error: &Error) -> Self {
        let mut failure = Self::without_source(Fault::of(error));
        if let Error::CallbackError { traceback, .. } = error {
            failure.traceback = traceback.clone();
        }
        if let Some((message, traceback)) = failure.message.split_once(TRACEBACK) {
            let parts = (message.to_owned(), traceback.to_owned());
            (failure.message, failure.traceback) = parts;
        }
        let mut parts = failure.message.splitn(3, ':');
        if let (Some(file), Some(line), Some(message)) = (parts.next(), parts.next(), parts.next())
            && let Ok(line) = line.parse()
        {
            failure.file = Some(file.to_owned());
            failure.line = Some(line);
            failure.message = message.trim_start().to_owned();
        }
        failure
    }

    pub(crate) fn here(lua: &Lua, fault: Fault) -> Self {
        let mut failure = Self::without_source(fault);
        for level in 0..MAX_FRAMES {
            let frame = lua.inspect_stack(level, |frame| {
                let file = frame
                    .source()
                    .source
                    .and_then(|source| source.strip_prefix('@').map(str::to_owned));
                let name = frame.names().name.map(|name| name.into_owned());
                (file, frame.current_line(), name)
            });
            let Some((file, line, name)) = frame else {
                break;
            };
            let (Some(file), Some(line)) = (file, line) else {
                continue;
            };
            if !failure.traceback.is_empty() {
                failure.traceback.push('\n');
            }
            failure.traceback.push_str(&format!("{file}:{line}"));
            if let Some(name) = name {
                failure.traceback.push_str(&format!(" in {name}"));
            }
            if failure.file.is_none() && !file.starts_with('@') {
                failure.file = Some(file);
                failure.line = Some(line);
            }
        }
        failure.drop_repeated_location();
        failure
    }

    fn drop_repeated_location(&mut self) {
        if let (Some(file), Some(line)) = (&self.file, self.line)
            && let Some(message) = self.message.strip_prefix(&format!("{file}:{line}: "))
        {
            self.message = message.to_owned();
        }
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let (Some(file), Some(line)) = (&self.file, self.line) {
            write!(f, "{file}:{line}: ")?;
        }
        write!(f, "{}: {}", self.kind.name(), self.message)
    }
}

impl std::error::Error for Failure {}

#[derive(Clone)]
pub(crate) struct Thrown {
    pub(crate) failure: Box<Failure>,
    pub(crate) value: Value,
}
