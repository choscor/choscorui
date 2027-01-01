use crate::failure::{Failure, Thrown};
use crate::fault::{Fault, Faults, Kind};
use crate::libraries::{self, AppFolders, Record};
use crate::mailbox::{Completion, Mail, Mailbox, Wake};
use crate::modules::{Module, Modules, load_file};
use crate::permissions::Permissions;
use crate::scheduler::{Scheduler, Task};
use crate::watchdog::{Halt, Watchdog};
use mlua::luau::InterruptHandle;
use mlua::{
    Error, FromLuaMulti, Function, IntoLuaMulti, Lua, LuaOptions, MultiValue, StdLib, Value,
};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::BTreeSet;
use std::fmt;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::Duration;

const TASK_LIMIT: Duration = Duration::from_secs(5);
const WORKERS: usize = 2;

#[derive(Debug)]
pub enum RuntimeError {
    AppRoot(PathBuf, std::io::Error),
    DuplicateModule(&'static str),
    Identifier(String),
    Load(Failure),
    Luau(Error),
    Thread(std::io::Error),
}

impl fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AppRoot(path, error) => {
                write!(f, "cannot open the app folder {}: {error}", path.display())
            }
            Self::DuplicateModule(name) => write!(f, "two modules are named {name}"),
            Self::Identifier(identifier) => {
                write!(f, "{identifier:?} is not a valid app identifier")
            }
            Self::Load(failure) => write!(f, "cannot load the app: {failure}"),
            Self::Luau(error) => write!(f, "cannot start Luau: {error}"),
            Self::Thread(error) => write!(f, "cannot start a background thread: {error}"),
        }
    }
}

impl std::error::Error for RuntimeError {}

impl From<Error> for RuntimeError {
    fn from(error: Error) -> Self {
        Self::Luau(error)
    }
}

pub(crate) struct Inner {
    pub(crate) scheduler: Scheduler,
    pub(crate) mailbox: Arc<Mailbox>,
    pub(crate) modules: Vec<Module>,
    permissions: Arc<Permissions>,
    identifier: Option<Arc<str>>,
    app_folders: Option<AppFolders>,
    pub(crate) on_error: Box<dyn Fn(&Failure)>,
    pub(crate) on_log: Rc<dyn Fn(&Record)>,
    pub(crate) run: Function,
    immediate: Function,
    waitable: Function,
    faults: Faults,
    thrown: Recorded,
    depth: Cell<usize>,
    watchdog: Watchdog,
    background: Option<tokio::runtime::Runtime>,
    root: Option<PathBuf>,
    pub(crate) files: RefCell<BTreeSet<PathBuf>>,
    pub(crate) starts: Cell<u64>,
    pub(crate) lua: Lua,
}

impl Inner {
    pub(crate) fn error_value(&self, fault: &Fault) -> Value {
        self.faults
            .value(&self.lua, fault)
            .unwrap_or_else(|error| Value::Error(Box::new(error)))
    }

    pub(crate) fn thrown(&self, fault: Fault) -> Thrown {
        let value = self.error_value(&fault);
        Thrown {
            failure: Box::new(Failure::without_source(fault)),
            value,
        }
    }

    pub(crate) fn described(&self, value: &Value) -> Thrown {
        self.thrown
            .take()
            .unwrap_or_else(|| self.thrown(Fault::of_value(value)))
    }

    pub(crate) fn guarded<R>(&self, call: impl FnOnce() -> mlua::Result<R>) -> Result<R, Thrown> {
        let depth = self.depth.get();
        if depth == 0 {
            self.thrown.replace(None);
            self.watchdog.begin();
        }
        self.depth.set(depth + 1);
        let called = call();
        self.depth.set(depth);
        let expired = depth == 0 && self.watchdog.end();
        match called {
            Ok(value) => Ok(value),
            Err(_) if expired && self.thrown.borrow().is_some() => Err(self.described(&Value::Nil)),
            Err(error) => {
                let failure = Box::new(Failure::from_error(&error));
                let value = self.error_value(&Fault::of(&error));
                Err(Thrown { failure, value })
            }
        }
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        self.scheduler.clear();
        if let Some(background) = self.background.take() {
            background.shutdown_background();
        }
    }
}

#[derive(Clone)]
pub struct Runtime {
    inner: Rc<Inner>,
}

impl From<Rc<Inner>> for Runtime {
    fn from(inner: Rc<Inner>) -> Self {
        Self { inner }
    }
}

impl Runtime {
    pub fn builder() -> RuntimeBuilder {
        RuntimeBuilder {
            app_root: None,
            modules: libraries::all(),
            permissions: Permissions::none(),
            identifier: None,
            task_limit: TASK_LIMIT,
            wake: Box::new(|| {}),
            on_log: Rc::new(|record| eprintln!("{record}")),
            on_error: Box::new(|failure| eprintln!("{failure}\n{}", failure.traceback)),
        }
    }

    pub fn lua(&self) -> &Lua {
        &self.inner.lua
    }

    pub fn load(&self, file: impl AsRef<Path>) -> Result<Function, RuntimeError> {
        let root = self.inner.root.clone().unwrap_or_default();
        let file = root.join(file);
        self.inner.files.borrow_mut().insert(file.clone());
        load_file(self.lua(), &root, &file)
            .map_err(|error| RuntimeError::Load(Failure::from_error(&error)))
    }

    pub fn files(&self) -> Vec<PathBuf> {
        self.inner.files.borrow().iter().cloned().collect()
    }

    pub fn restart<T, E>(&self, start: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
        let inner = &self.inner;
        let (earlier, files) = (inner.scheduler.tasks(), inner.files.take());
        inner.starts.set(inner.starts.get() + 1);
        let started = start();
        let stopped = if started.is_ok() {
            earlier
        } else {
            inner.files.borrow_mut().extend(files);
            let mut tasks = inner.scheduler.tasks();
            tasks.retain(|task| !earlier.iter().any(|other| Rc::ptr_eq(other, task)));
            tasks
        };
        for task in &stopped {
            inner.cancel_task(task);
        }
        started
    }

    pub fn spawn(&self, work: &Function, args: impl IntoLuaMulti) -> Result<TaskHandle, Fault> {
        Ok(TaskHandle {
            task: self.inner.spawn_task(work, args)?,
            runtime: self.downgrade(),
        })
    }

    pub fn call<R: FromLuaMulti>(
        &self,
        work: &Function,
        args: impl IntoLuaMulti,
    ) -> Result<R, Failure> {
        let lua = self.lua();
        let convert = |error: Error| Failure::from_error(&error);
        let mut args = args.into_lua_multi(lua).map_err(convert)?;
        args.push_front(Value::Function(work.clone()));
        let mut values = self
            .inner
            .guarded(|| self.inner.run.call::<MultiValue>(args))
            .map_err(|thrown| *thrown.failure)?;
        match values.pop_front() {
            Some(Value::Boolean(true)) => R::from_lua_multi(values, lua).map_err(convert),
            _ => {
                let value = values.pop_front().unwrap_or(Value::Nil);
                Err(*self.inner.described(&value).failure)
            }
        }
    }

    pub fn poll(&self) {
        self.inner.poll();
    }

    pub fn report(&self, failure: &Failure) {
        (self.inner.on_error)(failure);
    }

    pub fn function<A, R>(
        &self,
        name: impl Into<String>,
        call: impl Fn(&Lua, A) -> Result<R, Fault> + 'static,
    ) -> mlua::Result<Function>
    where
        A: FromLuaMulti,
        R: IntoLuaMulti,
    {
        let faults = self.faults();
        let name = name.into();
        let native = self.lua().create_function(move |lua, args: MultiValue| {
            let called = arguments(lua, args)
                .and_then(|args| call(lua, args))
                .map_err(|fault| fault.within(&name));
            match called {
                Ok(values) => tagged(Value::Boolean(true), values.into_lua_multi(lua)?),
                Err(fault) => tagged(
                    Value::Boolean(false),
                    MultiValue::from_iter([faults.value(lua, &fault)?]),
                ),
            }
        })?;
        self.inner.immediate.call(native)
    }

    pub fn waitable<A, F, T>(
        &self,
        name: impl Into<String>,
        begin: impl Fn(&Lua, A) -> Result<F, Fault> + 'static,
    ) -> mlua::Result<Function>
    where
        A: FromLuaMulti,
        F: Future<Output = Result<T, Fault>> + Send + 'static,
        T: IntoLuaMulti + Send + 'static,
    {
        let runtime = self.downgrade();
        let name: Arc<str> = name.into().into();
        self.waiting_function(name.to_string(), move |lua, args: A| {
            let inner = runtime.upgrade().ok_or_else(Fault::cancelled)?;
            let wait = inner.begin_wait(lua.current_thread())?;
            let work = begin(lua, args).inspect_err(|_| inner.forget_wait(wait))?;
            let (mailbox, name) = (inner.mailbox.clone(), name.clone());
            let background = inner.background.as_ref().ok_or_else(Fault::cancelled)?;
            let started = background.spawn(async move {
                let result = work.await;
                mailbox.post(Mail::Done(Completion {
                    wait,
                    deliver: Box::new(move |lua| {
                        result
                            .map_err(|fault| fault.within(&name))?
                            .into_lua_multi(lua)
                            .map_err(|error| Fault::of(&error))
                    }),
                }));
            });
            inner.abort_with(wait, started.abort_handle());
            Ok(None)
        })
    }

    pub(crate) fn waiting_function<A: FromLuaMulti>(
        &self,
        name: String,
        begin: impl Fn(&Lua, A) -> Result<Option<Result<MultiValue, Value>>, Fault> + 'static,
    ) -> mlua::Result<Function> {
        let faults = self.faults();
        let native = self.lua().create_function(move |lua, args: MultiValue| {
            let begun = arguments(lua, args)
                .and_then(|args| begin(lua, args))
                .map_err(|fault| fault.within(&name));
            match begun {
                Ok(None) => Ok(MultiValue::new()),
                Ok(Some(Ok(values))) => tagged(Value::Boolean(true), values),
                Ok(Some(Err(value))) => {
                    tagged(Value::Boolean(false), MultiValue::from_iter([value]))
                }
                Err(fault) => tagged(
                    Value::Boolean(false),
                    MultiValue::from_iter([faults.value(lua, &fault)?]),
                ),
            }
        })?;
        self.inner.waitable.call(native)
    }

    pub(crate) fn halt_handle(&self) -> Halt {
        self.inner.watchdog.halt_handle()
    }

    pub(crate) fn origin(&self) -> Origin {
        Origin {
            root: self.inner.root.clone(),
            identifier: self.inner.identifier.clone(),
            permissions: self.inner.permissions.clone(),
            mailbox: self.inner.mailbox.clone(),
        }
    }

    pub fn permissions(&self) -> Arc<Permissions> {
        self.inner.permissions.clone()
    }

    pub(crate) fn identifier(&self) -> Result<Arc<str>, Fault> {
        self.inner
            .identifier
            .clone()
            .ok_or_else(|| Fault::new(Kind::Invalid, "the app has no identifier"))
    }

    pub(crate) fn app_folders(&self) -> Option<AppFolders> {
        self.inner.app_folders.clone()
    }

    pub(crate) fn on_log(&self) -> Rc<dyn Fn(&Record)> {
        self.inner.on_log.clone()
    }

    pub(crate) fn faults(&self) -> Faults {
        self.inner.faults.clone()
    }

    pub(crate) fn downgrade(&self) -> Weak<Inner> {
        Rc::downgrade(&self.inner)
    }
}

pub(crate) struct Origin {
    root: Option<PathBuf>,
    identifier: Option<Arc<str>>,
    permissions: Arc<Permissions>,
    pub(crate) mailbox: Arc<Mailbox>,
}

impl Origin {
    pub(crate) fn builder(&self) -> RuntimeBuilder {
        let (logs, failures) = (self.mailbox.clone(), self.mailbox.clone());
        RuntimeBuilder {
            app_root: self.root.clone(),
            identifier: self.identifier.as_deref().map(str::to_owned),
            permissions: (*self.permissions).clone(),
            task_limit: Duration::MAX,
            ..Runtime::builder()
        }
        .on_log(move |record| logs.post(Mail::Log(record.clone())))
        .on_error(move |failure| {
            let failure = failure.clone();
            failures.post(Mail::Failed(Box::new(|| Some(failure))));
        })
    }
}

fn arguments<A: FromLuaMulti>(lua: &Lua, args: MultiValue) -> Result<A, Fault> {
    A::from_lua_multi(args, lua)
        .map_err(|error| Fault::new(Kind::Invalid, Fault::of(&error).message))
}

fn tagged(ok: Value, mut values: MultiValue) -> mlua::Result<MultiValue> {
    values.push_front(ok);
    Ok(values)
}

pub struct TaskHandle {
    task: Rc<Task>,
    runtime: Weak<Inner>,
}

impl TaskHandle {
    pub(crate) fn observe(&self) {
        self.task.observe();
    }

    pub fn cancel(&self) {
        if let Some(inner) = self.runtime.upgrade() {
            inner.cancel_task(&self.task);
        }
    }

    pub fn outcome(&self) -> Option<Result<MultiValue, Failure>> {
        self.task.outcome()
    }
}

pub struct RuntimeBuilder {
    app_root: Option<PathBuf>,
    modules: Vec<Module>,
    permissions: Permissions,
    identifier: Option<String>,
    task_limit: Duration,
    wake: Wake,
    on_log: Rc<dyn Fn(&Record)>,
    on_error: Box<dyn Fn(&Failure)>,
}

impl RuntimeBuilder {
    pub fn app_root(mut self, root: impl Into<PathBuf>) -> Self {
        self.app_root = Some(root.into());
        self
    }

    pub fn module(mut self, module: Module) -> Self {
        self.modules.push(module);
        self
    }

    pub fn permissions(mut self, permissions: Permissions) -> Self {
        self.permissions = permissions.separate();
        self
    }

    pub fn identifier(mut self, identifier: impl Into<String>) -> Self {
        self.identifier = Some(identifier.into());
        self
    }

    pub fn task_limit(mut self, limit: Duration) -> Self {
        self.task_limit = limit;
        self
    }

    pub fn on_wake(mut self, wake: impl Fn() + Send + Sync + 'static) -> Self {
        self.wake = Box::new(wake);
        self
    }

    pub fn on_log(mut self, on_log: impl Fn(&Record) + 'static) -> Self {
        self.on_log = Rc::new(on_log);
        self
    }

    pub fn on_error(mut self, on_error: impl Fn(&Failure) + 'static) -> Self {
        self.on_error = Box::new(on_error);
        self
    }

    pub fn build(self) -> Result<Runtime, RuntimeError> {
        for (index, module) in self.modules.iter().enumerate() {
            if self.modules[..index]
                .iter()
                .any(|other| other.name == module.name)
            {
                return Err(RuntimeError::DuplicateModule(module.name));
            }
        }
        let root = self
            .app_root
            .map(|root| {
                root.canonicalize()
                    .map_err(|error| RuntimeError::AppRoot(root, error))
            })
            .transpose()?;
        let identifier = match self.identifier {
            Some(identifier) if !is_identifier(&identifier) => {
                return Err(RuntimeError::Identifier(identifier));
            }
            identifier => identifier.map(Arc::from),
        };
        let app_folders = identifier.as_deref().and_then(AppFolders::of);
        let permissions = app_folders
            .iter()
            .flat_map(|folders| [&folders.data, &folders.cache])
            .fold(self.permissions, |permissions, folder| {
                permissions.allow_read(folder).allow_write(folder)
            });
        let background = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(WORKERS)
            .thread_name("choscorui-luau")
            .enable_all()
            .build()
            .map_err(RuntimeError::Thread)?;
        let lua = Lua::new_with(StdLib::ALL_SAFE, LuaOptions::new())?;
        let faults = Faults::new(&lua)?;
        let thrown = Rc::new(RefCell::new(None));
        let (immediate, waitable, run) = bootstrap(&lua, &faults, &thrown)?;
        let interrupt = install_interrupt(&lua, &faults, &thrown, self.task_limit);
        let watchdog = Watchdog::start(interrupt, self.task_limit).map_err(RuntimeError::Thread)?;
        let inner = Rc::new(Inner {
            scheduler: Scheduler::default(),
            mailbox: Arc::new(Mailbox::new(self.wake)),
            modules: self.modules,
            permissions: Arc::new(permissions),
            identifier,
            app_folders,
            on_error: self.on_error,
            on_log: self.on_log,
            run,
            immediate,
            waitable,
            faults,
            thrown,
            depth: Cell::default(),
            watchdog,
            background: Some(background),
            root: root.clone(),
            files: RefCell::default(),
            starts: Cell::default(),
            lua,
        });
        let require = Modules::new(Rc::downgrade(&inner), root);
        let require = inner.lua.create_require_function(require)?;
        inner.lua.globals().raw_set("require", require)?;
        inner.lua.sandbox(true)?;
        Ok(Runtime { inner })
    }
}

fn is_identifier(text: &str) -> bool {
    text.split('.').count() >= 2
        && text.split('.').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
}

type Recorded = Rc<RefCell<Option<Thrown>>>;

fn bootstrap(
    lua: &Lua,
    faults: &Faults,
    thrown: &Recorded,
) -> mlua::Result<(Function, Function, Function)> {
    let recorded = thrown.clone();
    let describe = lua.create_function(move |lua, value: Value| {
        let mut slot = recorded.borrow_mut();
        if slot.is_none() {
            *slot = Some(Thrown {
                failure: Box::new(Failure::here(lua, Fault::of_value(&value))),
                value: value.clone(),
            });
        }
        Ok(value)
    })?;
    let faults = faults.clone();
    let not_in_task = lua.create_function(move |lua, ()| {
        faults.value(
            lua,
            &Fault::new(
                Kind::Invalid,
                "this call waits, so it must run inside a task; use task.spawn",
            ),
        )
    })?;
    lua.load(include_str!("../luau/bootstrap.luau"))
        .set_name("=choscorui")
        .call((describe, not_in_task))
}

fn install_interrupt(
    lua: &Lua,
    faults: &Faults,
    thrown: &Recorded,
    limit: Duration,
) -> InterruptHandle {
    let own: Rc<OnceCell<InterruptHandle>> = Rc::default();
    let (again, faults, thrown) = (own.clone(), faults.clone(), thrown.clone());
    let interrupt = lua.set_interrupt_oneshot(move |lua| {
        if let Some(interrupt) = again.get() {
            interrupt.arm();
        }
        let fault = Fault::new(
            Kind::Timeout,
            format!("the code ran for more than {limit:?} without waiting"),
        );
        let mut slot = thrown.borrow_mut();
        if slot.is_none() {
            *slot = Some(Thrown {
                failure: Box::new(Failure::here(lua, fault.clone())),
                value: faults.value(lua, &fault)?,
            });
        }
        Err(Error::external(fault))
    });
    let _ = own.set(interrupt.clone());
    interrupt
}
