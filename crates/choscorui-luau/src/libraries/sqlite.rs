use super::{Natives, blocking, invalid};
use crate::fault::{Fault, Kind};
use crate::modules::Module;
use crate::permissions::{Access, Links};
use mlua::{FromLua, IntoLua, Lua, Table, UserData, UserDataRef, Value};
use rusqlite::hooks::{AuthAction, AuthContext, Authorization};
use rusqlite::types::{Assign, Value as Sql, ValueRef};
use rusqlite::{Connection, Error, ErrorCode, OpenFlags, Row, Statement, ToSql, ffi};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::runtime::Handle;
use tokio::sync::{Mutex, OwnedMutexGuard};

const PATIENCE: Duration = Duration::from_secs(5);
const OPERATIONS_PER_CHECK: i32 = 1000;
const MAX_WHOLE: i64 = 1 << 53;

struct Session {
    connection: Option<Connection>,
    own: Arc<AtomicBool>,
    home: Option<(OwnedMutexGuard<Self>, Handle)>,
}

type Shared = Arc<Mutex<Session>>;

struct Database(Option<Shared>);

impl UserData for Database {}

impl Database {
    fn shared(&self) -> Result<Shared, Fault> {
        self.0.clone().ok_or_else(closed)
    }
}

pub(super) fn module() -> Module {
    Module::new(
        "sqlite",
        include_str!("../../luau/sqlite.luau"),
        |runtime| {
            Ok(Natives::new(runtime, "sqlite")?
                .value("null", Value::NULL)?
                .files("open", |allowed, path: Option<String>| {
                    let file = path
                        .as_deref()
                        .map(|path| allowed.path(path, Access::Write, Links::Follow))
                        .transpose()?;
                    let session = Session::open(file.as_deref()).map_err(problem)?;
                    Ok(Database(Some(Arc::new(Mutex::new(session)))))
                })?
                .waitable(
                    "execute",
                    |_, (database, sql, values): (UserDataRef<Database>, String, Parameters)| {
                        let shared = database.shared()?;
                        Ok(work(shared, move |session| {
                            let connection = session.connection()?;
                            let mut statement = connection.prepare_cached(&sql).map_err(problem)?;
                            values.bind(&mut statement)?;
                            let changes = statement.raw_execute().map_err(problem)?;
                            Ok((changes, whole(connection.last_insert_rowid())?))
                        }))
                    },
                )?
                .waitable(
                    "query",
                    |_,
                     (database, sql, values, limit): (
                        UserDataRef<Database>,
                        String,
                        Parameters,
                        Option<usize>,
                    )| {
                        let shared = database.shared()?;
                        Ok(work(shared, move |session| {
                            let connection = session.connection()?;
                            let mut statement = connection.prepare_cached(&sql).map_err(problem)?;
                            values.bind(&mut statement)?;
                            let names: Vec<String> =
                                statement.column_names().map(str::to_owned).collect();
                            let mut found = Vec::new();
                            let mut rows = statement.raw_query();
                            while limit.is_none_or(|limit| found.len() < limit) {
                                match rows.next().map_err(problem)? {
                                    Some(row) => found.push(read(row, names.len())?),
                                    None => break,
                                }
                            }
                            Ok(Rows { names, found })
                        }))
                    },
                )?
                .waitable("begin", |_, database: UserDataRef<Database>| {
                    let shared = database.shared()?;
                    Ok(async move {
                        let mut home = lease(shared).await?;
                        let connection = home.connection.take().ok_or_else(closed)?;
                        let session = Session {
                            connection: Some(connection),
                            own: home.own.clone(),
                            home: Some((home, Handle::current())),
                        };
                        let shared = Arc::new(Mutex::new(session));
                        work(shared.clone(), |session| {
                            session.control("BEGIN IMMEDIATE").map_err(problem)
                        })
                        .await?;
                        Ok(Database(Some(shared)))
                    })
                })?
                .waitable("commit", |_, database: UserDataRef<Database>| {
                    let shared = database.shared()?;
                    Ok(async move {
                        let mut session = lease(shared).await?;
                        blocking(move || {
                            session.control("COMMIT").map_err(problem)?;
                            session.go_home();
                            Ok(())
                        })
                        .await
                    })
                })?
                .function("release", |_, database: mlua::AnyUserData| {
                    database
                        .borrow_mut::<Database>()
                        .map_err(super::luau)?
                        .0
                        .take();
                    Ok(())
                })?
                .waitable(
                    "migrate",
                    |_, (database, steps): (UserDataRef<Database>, Vec<String>)| {
                        let shared = database.shared()?;
                        Ok(work(shared, move |session| {
                            session.control("BEGIN IMMEDIATE").map_err(problem)?;
                            let migrated = session
                                .migrate(&steps)
                                .and_then(|()| session.control("COMMIT").map_err(problem));
                            if migrated.is_err() {
                                let _ = session.control("ROLLBACK");
                            }
                            migrated
                        }))
                    },
                )?
                .waitable("compact", |_, database: UserDataRef<Database>| {
                    let shared = database.shared()?;
                    Ok(work(shared, |session| {
                        session.control("VACUUM").map_err(problem)
                    }))
                })?
                .waitable("close", |_, database: UserDataRef<Database>| {
                    let shared = database.shared()?;
                    Ok(async move {
                        let mut session = lease(shared).await?;
                        blocking(move || {
                            drop(session.connection.take());
                            Ok(())
                        })
                        .await
                    })
                })?
                .finish())
        },
    )
}

impl Session {
    fn open(file: Option<&Path>) -> rusqlite::Result<Self> {
        let mut connection = match file {
            Some(file) => Connection::open_with_flags(
                file,
                OpenFlags::SQLITE_OPEN_READ_WRITE
                    | OpenFlags::SQLITE_OPEN_CREATE
                    | OpenFlags::SQLITE_OPEN_NO_MUTEX
                    | OpenFlags::SQLITE_OPEN_NOFOLLOW,
            )?,
            None => Connection::open_in_memory()?,
        };
        connection.busy_timeout(PATIENCE)?;
        connection.pragma_update(None, "journal_mode", "WAL")?;
        connection.pragma_update(None, "synchronous", "NORMAL")?;
        connection.pragma_update(None, "foreign_keys", true)?;
        let own = Arc::new(AtomicBool::new(false));
        let controls = own.clone();
        connection.authorizer(Some(move |context: AuthContext<'_>| {
            authorize(&context.action, controls.load(Ordering::Relaxed))
        }))?;
        Ok(Self {
            connection: Some(connection),
            own,
            home: None,
        })
    }

    fn connection(&self) -> Result<&Connection, Fault> {
        self.connection.as_ref().ok_or_else(closed)
    }

    fn control(&self, sql: &str) -> rusqlite::Result<()> {
        let Some(connection) = &self.connection else {
            return Err(Error::InvalidQuery);
        };
        self.own.store(true, Ordering::Relaxed);
        let done = connection.execute_batch(sql);
        self.own.store(false, Ordering::Relaxed);
        done
    }

    fn migrate(&self, steps: &[String]) -> Result<(), Fault> {
        let connection = self.connection()?;
        let version = connection
            .pragma_query_value(None, "user_version", |row| row.get::<_, u32>(0))
            .map_err(problem)? as usize;
        let steps = steps.get(version..).ok_or_else(|| {
            invalid(format!(
                "the database is at version {version}, which is newer than the app"
            ))
        })?;
        for (index, step) in steps.iter().enumerate() {
            let number = version + index + 1;
            connection.execute_batch(step).map_err(|error| {
                let fault = problem(error);
                Fault::new(fault.kind, format!("step {number}: {}", fault.message))
            })?;
        }
        connection
            .pragma_update(None, "user_version", (version + steps.len()) as i64)
            .map_err(problem)
    }

    fn go_home(&mut self) {
        if let Some((mut home, _)) = self.home.take() {
            home.connection = self.connection.take();
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if let (Some(connection), Some((mut home, background))) =
            (self.connection.take(), self.home.take())
        {
            background.spawn_blocking(move || {
                home.connection = Some(connection);
                if home.control("ROLLBACK").is_err()
                    && home
                        .connection
                        .as_ref()
                        .is_some_and(|connection| !connection.is_autocommit())
                {
                    home.connection = None;
                }
            });
        }
    }
}

fn authorize(action: &AuthAction<'_>, own: bool) -> Authorization {
    let allowed = match action {
        AuthAction::Transaction { .. }
        | AuthAction::Savepoint { .. }
        | AuthAction::Attach { .. } => own,
        AuthAction::Detach { .. } => true,
        AuthAction::Unknown { .. } => false,
        AuthAction::Pragma { pragma_name, .. } => {
            !pragma_name.to_ascii_lowercase().ends_with("_directory")
        }
        _ => true,
    };
    if allowed {
        Authorization::Allow
    } else {
        Authorization::Deny
    }
}

async fn lease(shared: Shared) -> Result<OwnedMutexGuard<Session>, Fault> {
    tokio::time::timeout(PATIENCE, shared.lock_owned())
        .await
        .map_err(|_| {
            Fault::new(
                Kind::Timeout,
                format!("other work used the database for more than {PATIENCE:?}"),
            )
        })
}

struct StopOnDrop(Arc<AtomicBool>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

async fn work<T: Send + 'static>(
    shared: Shared,
    work: impl FnOnce(&Session) -> Result<T, Fault> + Send + 'static,
) -> Result<T, Fault> {
    let mut session = lease(shared).await?;
    let stop = StopOnDrop(Arc::default());
    let stopped = stop.0.clone();
    blocking(move || {
        let connection = session.connection.as_mut().ok_or_else(closed)?;
        connection
            .progress_handler(
                OPERATIONS_PER_CHECK,
                Some(move || stopped.load(Ordering::Relaxed)),
            )
            .map_err(problem)?;
        let done = work(&session);
        if let Some(connection) = session.connection.as_mut() {
            connection
                .progress_handler(0, None::<fn() -> bool>)
                .map_err(problem)?;
        }
        done
    })
    .await
}

fn closed() -> Fault {
    invalid("the database or the transaction is closed")
}

fn problem(error: Error) -> Fault {
    let kind = match &error {
        Error::SqliteFailure(failure, _) => match failure.code {
            ErrorCode::ConstraintViolation
                if matches!(
                    failure.extended_code.get(),
                    ffi::SQLITE_CONSTRAINT_UNIQUE | ffi::SQLITE_CONSTRAINT_PRIMARYKEY
                ) =>
            {
                Kind::AlreadyExists
            }
            ErrorCode::OperationInterrupted => return Fault::cancelled(),
            ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked => Kind::Timeout,
            ErrorCode::AuthorizationForStatementDenied
            | ErrorCode::PermissionDenied
            | ErrorCode::ReadOnly => Kind::Permission,
            ErrorCode::CannotOpen
            | ErrorCode::DiskFull
            | ErrorCode::OutOfMemory
            | ErrorCode::SystemIoFailure => Kind::System,
            _ => Kind::Invalid,
        },
        _ => Kind::Invalid,
    };
    Fault::new(kind, error.to_string())
}

fn whole(value: i64) -> Result<i64, Fault> {
    if value.unsigned_abs() > MAX_WHOLE.unsigned_abs() {
        return Err(invalid(format!(
            "{value} is too large for a Luau number; select it as text"
        )));
    }
    Ok(value)
}

fn read(row: &Row<'_>, columns: usize) -> Result<Vec<Sql>, Fault> {
    (0..columns)
        .map(|column| {
            Ok(match row.get_ref(column).map_err(problem)? {
                ValueRef::Integer(value) => Sql::Integer(whole(value)?),
                _ => row.get(column).map_err(problem)?,
            })
        })
        .collect()
}

struct Rows {
    names: Vec<String>,
    found: Vec<Vec<Sql>>,
}

impl IntoLua for Rows {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        let names = self
            .names
            .iter()
            .map(|name| lua.create_string(name))
            .collect::<mlua::Result<Vec<_>>>()?;
        let rows = lua.create_table_with_capacity(self.found.len(), 0)?;
        for values in self.found {
            let row = lua.create_table_with_capacity(0, names.len())?;
            for (name, value) in names.iter().zip(values) {
                let value = match value {
                    Sql::Null => Value::Nil,
                    Sql::Integer(value) => value.into_lua(lua)?,
                    Sql::Real(value) => Value::Number(value),
                    Sql::Text(text) => text.into_lua(lua)?,
                    Sql::Blob(bytes) => Value::Buffer(lua.create_buffer(bytes)?),
                };
                row.raw_set(name, value)?;
            }
            rows.raw_push(row)?;
        }
        Ok(Value::Table(rows))
    }
}

struct Parameter(Sql);

impl ToSql for Parameter {
    fn to_sql(&self, target: Assign<'_>) -> rusqlite::Result<()> {
        self.0.to_sql(target)
    }
}

impl FromLua for Parameter {
    fn from_lua(value: Value, _: &Lua) -> mlua::Result<Self> {
        Ok(Self(match value {
            value if value.is_null() => Sql::Null,
            Value::Boolean(value) => Sql::Integer(value.into()),
            Value::Integer(value) => Sql::Integer(value),
            Value::Number(value) if value.fract() == 0.0 && value.abs() <= MAX_WHOLE as f64 => {
                Sql::Integer(value as i64)
            }
            Value::Number(value) => Sql::Real(value),
            Value::String(text) => Sql::Text(
                super::utf8(&text, "the text; use a buffer for bytes, because it")
                    .map_err(mlua::Error::external)?,
            ),
            Value::Buffer(bytes) => Sql::Blob(bytes.to_vec()),
            other => {
                return Err(mlua::Error::external(invalid(format!(
                    "a {} cannot be stored",
                    other.type_name()
                ))));
            }
        }))
    }
}

enum Parameters {
    Listed(Vec<Parameter>),
    Named(Vec<(String, Parameter)>),
}

impl FromLua for Parameters {
    fn from_lua(value: Value, lua: &Lua) -> mlua::Result<Self> {
        let Some(table) = Option::<Table>::from_lua(value, lua)? else {
            return Ok(Self::Listed(Vec::new()));
        };
        let length = table.raw_len();
        let pairs = table.pairs::<Value, Parameter>();
        if length > 0 {
            if pairs.count() != length {
                return Err(mlua::Error::external(invalid(
                    "the values must be one list without gaps, or only names",
                )));
            }
            return table
                .sequence_values()
                .collect::<mlua::Result<_>>()
                .map(Self::Listed);
        }
        table.pairs().collect::<mlua::Result<_>>().map(Self::Named)
    }
}

impl Parameters {
    fn bind(&self, statement: &mut Statement<'_>) -> Result<(), Fault> {
        let wanted = statement.parameter_count();
        let given = match self {
            Self::Listed(values) => values.len(),
            Self::Named(values) => values.len(),
        };
        if wanted != given {
            return Err(invalid(format!(
                "the statement needs {wanted} values, not {given}"
            )));
        }
        match self {
            Self::Listed(values) => {
                for (index, value) in values.iter().enumerate() {
                    statement
                        .raw_bind_parameter(index + 1, value)
                        .map_err(problem)?;
                }
            }
            Self::Named(values) => {
                for (name, value) in values {
                    let index = [':', '@', '$']
                        .iter()
                        .find_map(|sign| {
                            statement
                                .parameter_index(&format!("{sign}{name}"))
                                .ok()
                                .flatten()
                        })
                        .ok_or_else(|| invalid(format!("the statement has no value :{name}")))?;
                    statement
                        .raw_bind_parameter(index, value)
                        .map_err(problem)?;
                }
            }
        }
        Ok(())
    }
}
