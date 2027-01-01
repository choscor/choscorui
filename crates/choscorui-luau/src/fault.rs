use mlua::{Error, Function, Lua, MetaMethod, Table, Value};
use std::error::Error as _;
use std::fmt;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    AlreadyExists,
    Cancelled,
    Invalid,
    Network,
    NotFound,
    Permission,
    Runtime,
    System,
    Timeout,
    Unsupported,
}

impl Kind {
    pub const ALL: [Self; 10] = [
        Self::AlreadyExists,
        Self::Cancelled,
        Self::Invalid,
        Self::Network,
        Self::NotFound,
        Self::Permission,
        Self::Runtime,
        Self::System,
        Self::Timeout,
        Self::Unsupported,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::AlreadyExists => "alreadyExists",
            Self::Cancelled => "cancelled",
            Self::Invalid => "invalid",
            Self::Network => "network",
            Self::NotFound => "notFound",
            Self::Permission => "permission",
            Self::Runtime => "runtime",
            Self::System => "system",
            Self::Timeout => "timeout",
            Self::Unsupported => "unsupported",
        }
    }

    pub(crate) fn from_name(name: &[u8]) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.name().as_bytes() == name)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Fault {
    pub kind: Kind,
    pub message: String,
}

impl Fault {
    pub fn new(kind: Kind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    pub(crate) fn cancelled() -> Self {
        Self::new(Kind::Cancelled, "the task was cancelled")
    }

    pub(crate) fn io(error: &std::io::Error, subject: &str) -> Self {
        use std::io::ErrorKind;
        let kind = match error.kind() {
            ErrorKind::NotFound => Kind::NotFound,
            ErrorKind::AlreadyExists => Kind::AlreadyExists,
            ErrorKind::PermissionDenied => Kind::Permission,
            ErrorKind::TimedOut => Kind::Timeout,
            _ => Kind::System,
        };
        Self::new(kind, format!("{subject}: {error}"))
    }

    pub(crate) fn within(self, name: &str) -> Self {
        if self.kind == Kind::Cancelled {
            return self;
        }
        Self::new(self.kind, format!("{name}: {}", self.message))
    }

    pub(crate) fn of(error: &Error) -> Self {
        match error {
            Error::CallbackError { cause, .. } => Self::of(cause),
            Error::ExternalError(cause) => cause
                .downcast_ref::<Self>()
                .cloned()
                .unwrap_or_else(|| Self::new(Kind::Runtime, cause.to_string())),
            Error::RuntimeError(message) | Error::SyntaxError { message, .. } => {
                Self::new(Kind::Runtime, message)
            }
            other => Self::new(
                Kind::Runtime,
                other
                    .source()
                    .map_or_else(|| other.to_string(), |cause| cause.to_string()),
            ),
        }
    }

    pub(crate) fn of_value(value: &Value) -> Self {
        match value {
            Value::Error(error) => Self::of(error),
            Value::Table(table) => {
                let kind = match table.raw_get("kind") {
                    Ok(Value::String(name)) => Kind::from_name(&name.as_bytes()),
                    _ => None,
                };
                let message = match table.raw_get("message") {
                    Ok(Value::String(message)) => message.to_string_lossy(),
                    _ => "a table without a message was thrown".to_owned(),
                };
                Self::new(kind.unwrap_or(Kind::Runtime), message)
            }
            Value::String(message) => Self::new(Kind::Runtime, message.to_string_lossy()),
            other => Self::new(
                Kind::Runtime,
                other
                    .to_string()
                    .unwrap_or_else(|_| other.type_name().to_owned()),
            ),
        }
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.kind.name(), self.message)
    }
}

impl std::error::Error for Fault {}

#[derive(Clone)]
pub(crate) struct Faults {
    metatable: Table,
}

impl Faults {
    pub(crate) fn new(lua: &Lua) -> mlua::Result<Self> {
        let describe: Function =
            lua.create_function(|_, error: Table| error.raw_get::<Value>("message"))?;
        let metatable = lua.create_table()?;
        metatable.raw_set(MetaMethod::ToString.name(), describe)?;
        metatable.set_readonly(true);
        Ok(Self { metatable })
    }

    pub(crate) fn value(&self, lua: &Lua, fault: &Fault) -> mlua::Result<Value> {
        let error = lua.create_table_with_capacity(0, 2)?;
        error.raw_set("kind", fault.kind.name())?;
        error.raw_set("message", fault.message.as_str())?;
        error.set_metatable(Some(self.metatable.clone()))?;
        error.set_readonly(true);
        Ok(Value::Table(error))
    }
}
