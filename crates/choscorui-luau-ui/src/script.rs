use crate::documents;
use crate::extras;
use crate::kept::Kept;
use crate::language::{self, Language};
use crate::parse::Parsed;
use crate::problem::{Problem, Severity, Site};
use crate::settings::{self, Settings};
use crate::theme::{Look, Sheet};
use crate::toasts::{self, Notices};
use crate::watch::Themes;
use crate::windows::Windows;
use choscorui::compose::view::{FocusedValue, Gathered};
use choscorui::{Documents, Property, Runtime};
use choscorui_luau::mlua::{
    self, AnyUserData, Function, IntoLuaMulti, Lua, Table, UserData, Value,
};
use choscorui_luau::{Failure, Permissions, Runtime as LuauRuntime, TaskHandle};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::Arc;

pub(crate) trait Host {
    fn runtime(&self) -> &LuauRuntime;
    fn report(&self, problem: Problem);
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Phase {
    Build,
    Live,
    Action,
}

#[derive(Default)]
pub(crate) struct Registered {
    pub effects: Vec<Function>,
    pub tasks: Vec<Function>,
    pub cleanups: Vec<Function>,
}

pub(crate) struct Script {
    pub reactive: Runtime,
    pub look: Look,
    host: RefCell<Option<Weak<dyn Host>>>,
    phases: RefCell<Vec<Phase>>,
    frames: RefCell<Vec<Registered>>,
    dead: Rc<RefCell<Vec<u64>>>,
    leaving: RefCell<Vec<Leaving>>,
    warned: RefCell<HashSet<Site>>,
    settling: Cell<bool>,
    pub themes: Themes,
    pub kept: Option<Kept>,
    pub root: PathBuf,
    pub windows: Windows,
    pub notices: Rc<Notices>,
    pub settings: Settings,
    pub language: Language,
    pub documents: OnceCell<Documents<Value>>,
    reloads: Property<u64>,
    drawn: Cell<u64>,
}

pub(crate) enum Leaving {
    Run(Function),
    Cancel(TaskHandle),
}

enum Source {
    Version(Property<u64>),
    Derived(Property<Value>),
    Focused(FocusedValue<Value>),
    Gathered(Gathered<Value>),
}

struct Signal {
    source: Source,
    dead: Rc<RefCell<Vec<u64>>>,
}

impl UserData for Signal {}

impl Drop for Signal {
    fn drop(&mut self) {
        let id = match &self.source {
            Source::Version(property) => property.identity(),
            Source::Derived(property) => property.identity(),
            Source::Focused(value) => value.identity(),
            Source::Gathered(values) => values.identity(),
        };
        self.dead.borrow_mut().push(id);
    }
}

pub(crate) struct Entered<'a>(&'a RefCell<Vec<Phase>>);

impl Drop for Entered<'_> {
    fn drop(&mut self) {
        self.0.borrow_mut().pop();
    }
}

impl Script {
    pub fn new(reactive: Runtime, root: PathBuf, watch: bool) -> Rc<Self> {
        Rc::new(Self {
            look: Look::new(&reactive),
            themes: Themes::default(),
            kept: watch.then(|| Kept::new(root.clone())),
            root,
            windows: Windows::default(),
            notices: Rc::default(),
            settings: Settings::default(),
            language: Language::new(&reactive),
            documents: OnceCell::new(),
            reloads: reactive.property(0),
            drawn: Cell::new(0),
            reactive,
            host: RefCell::new(None),
            phases: RefCell::default(),
            frames: RefCell::default(),
            dead: Rc::default(),
            leaving: RefCell::default(),
            warned: RefCell::default(),
            settling: Cell::new(false),
        })
    }

    pub fn set_host(&self, host: Weak<dyn Host>) {
        *self.host.borrow_mut() = Some(host);
    }

    fn host(&self) -> Option<Rc<dyn Host>> {
        self.host.borrow().as_ref().and_then(Weak::upgrade)
    }

    pub fn permissions(&self) -> Option<Arc<Permissions>> {
        Some(self.host()?.runtime().permissions())
    }

    pub fn enter(&self, phase: Phase) -> Entered<'_> {
        self.phases.borrow_mut().push(phase);
        Entered(&self.phases)
    }

    pub fn phase(&self) -> Option<Phase> {
        self.phases.borrow().last().copied()
    }

    pub fn report(&self, problem: Problem) {
        if problem.severity == Severity::Warning
            && !self.warned.borrow_mut().insert(problem.site.clone())
        {
            return;
        }
        match self.host() {
            Some(host) => host.report(problem),
            None => eprintln!("{problem}"),
        }
    }

    pub fn fail(&self, error: &mlua::Error) {
        self.report(Problem::from(&Failure::from_error(error)));
    }

    pub fn call(
        &self,
        phase: Phase,
        function: &Function,
        args: impl IntoLuaMulti,
    ) -> Result<Value, Problem> {
        let _phase = self.enter(phase);
        let Some(host) = self.host() else {
            return Err(Problem::error(&Site::default(), "the app has closed"));
        };
        host.runtime()
            .call(function, args)
            .map_err(|failure| Problem::from(&failure))
    }

    pub fn collect<R>(&self, build: impl FnOnce() -> R) -> (R, Registered) {
        self.frames.borrow_mut().push(Registered::default());
        let result = build();
        let registered = self.frames.borrow_mut().pop().unwrap_or_default();
        (result, registered)
    }

    pub fn act(&self, action: &Function, args: impl IntoLuaMulti) {
        drop(self.start(action, args));
    }

    pub fn with_lua<T>(&self, make: impl FnOnce(&Lua) -> mlua::Result<T>) -> Option<T> {
        make(self.host()?.runtime().lua()).ok()
    }

    pub fn table(&self) -> mlua::Result<Table> {
        let host = self
            .host()
            .ok_or_else(|| mlua::Error::runtime("the app has closed"))?;
        host.runtime().lua().create_table()
    }

    pub fn start(&self, action: &Function, args: impl IntoLuaMulti) -> Option<TaskHandle> {
        match self.host()?.runtime().spawn(action, args) {
            Ok(task) => Some(task),
            Err(fault) => {
                self.report(Problem::error(&Site::default(), fault.message));
                None
            }
        }
    }

    pub fn sheet(&self, theme: &Table) -> Option<Sheet> {
        self.reloads.with(|_| ());
        let file: String = theme.raw_get("__file").unwrap_or_default();
        let latest = theme
            .raw_get::<Option<usize>>("__number")
            .ok()
            .flatten()
            .and_then(|number| self.themes.latest(&file, number));
        Sheet::parse(latest.as_ref().unwrap_or(theme))
            .map_err(|problem| self.report(problem))
            .ok()
    }

    pub fn themes_changed(&self) {
        self.reloads.update(|count| *count += 1);
    }

    pub fn restyled(&self) -> bool {
        let version = self.look.version();
        self.drawn.replace(version) != version
    }

    pub fn leave(&self, leaving: Leaving) {
        self.leaving.borrow_mut().push(leaving);
    }

    pub fn settle(&self) {
        if self.settling.replace(true) {
            return;
        }
        loop {
            let leaving = std::mem::take(&mut *self.leaving.borrow_mut());
            if leaving.is_empty() {
                break;
            }
            for leaving in leaving {
                match leaving {
                    Leaving::Run(function) => self.act(&function, ()),
                    Leaving::Cancel(task) => task.cancel(),
                }
            }
        }
        let dead = std::mem::take(&mut *self.dead.borrow_mut());
        for id in dead {
            self.reactive.dispose(id);
        }
        self.settling.set(false);
    }

    fn register(&self, add: impl FnOnce(&mut Registered)) -> bool {
        match self.frames.borrow_mut().last_mut() {
            Some(frame) => {
                add(frame);
                true
            }
            None => false,
        }
    }

    fn signal(&self, source: Source) -> Signal {
        Signal {
            source,
            dead: self.dead.clone(),
        }
    }

    fn derive(self: &Rc<Self>, compute: Function) -> Signal {
        let script = Rc::downgrade(self);
        let last = RefCell::new(Value::Nil);
        let property = self.reactive.computed(move || {
            let Some(script) = script.upgrade() else {
                return Value::Nil;
            };
            match script.call(Phase::Live, &compute, ()) {
                Ok(value) => *last.borrow_mut() = value,
                Err(problem) => script.report(problem),
            }
            last.borrow().clone()
        });
        self.signal(Source::Derived(property))
    }

    pub fn native(self: &Rc<Self>, lua: &Lua) -> mlua::Result<Table> {
        let table = lua.create_table()?;
        let script = self.clone();
        table.raw_set(
            "signal",
            lua.create_function(move |_, ()| {
                let property = script.reactive.property(0_u64);
                Ok(script.signal(Source::Version(property)))
            })?,
        )?;
        if self.kept.is_some() {
            let script = self.clone();
            let remember = move |_: &Lua, (file, line, state): (String, usize, Table)| {
                let kept = script.kept.as_ref();
                Ok(kept.and_then(|kept| kept.remember(file, line, state)))
            };
            table.raw_set("remember", lua.create_function(remember)?)?;
        }
        let script = self.clone();
        table.raw_set(
            "track",
            lua.create_function(move |_, signal: AnyUserData| {
                match &signal.borrow::<Signal>()?.source {
                    Source::Version(property) => property.with(|_| ()),
                    Source::Derived(property) => property.with(|_| ()),
                    Source::Focused(value) => drop(value.get()),
                    Source::Gathered(values) => values.track(),
                }
                Ok(script.phase() == Some(Phase::Build))
            })?,
        )?;
        table.raw_set(
            "changed",
            lua.create_function(|_, signal: AnyUserData| {
                let property = match &signal.borrow::<Signal>()?.source {
                    Source::Version(property) => property.clone(),
                    Source::Derived(_) | Source::Focused(_) | Source::Gathered(_) => return Ok(()),
                };
                property.update(|version| *version += 1);
                Ok(())
            })?,
        )?;
        let script = self.clone();
        table.raw_set(
            "writable",
            lua.create_function(move |_, ()| Ok(script.phase() != Some(Phase::Live)))?,
        )?;
        let script = self.clone();
        table.raw_set(
            "derive",
            lua.create_function(move |_, compute: Function| Ok(script.derive(compute)))?,
        )?;
        let script = self.clone();
        table.raw_set(
            "focus",
            lua.create_function(move |_, ()| {
                let value = FocusedValue::new(&script.reactive);
                Ok(script.signal(Source::Focused(value)))
            })?,
        )?;
        let script = self.clone();
        table.raw_set(
            "gather",
            lua.create_function(move |_, ()| {
                let values = Gathered::new(&script.reactive);
                Ok(script.signal(Source::Gathered(values)))
            })?,
        )?;
        table.raw_set(
            "derived",
            lua.create_function(|lua, signal: AnyUserData| {
                Ok(match &signal.borrow::<Signal>()?.source {
                    Source::Derived(property) => property.get_untracked(),
                    Source::Focused(value) => value.get_untracked().unwrap_or(Value::Nil),
                    Source::Gathered(values) => {
                        Value::Table(lua.create_sequence_from(values.get_untracked())?)
                    }
                    Source::Version(_) => Value::Nil,
                })
            })?,
        )?;
        let script = self.clone();
        table.raw_set(
            "effect",
            lua.create_function(move |_, run: Function| {
                Ok(script.register(|frame| frame.effects.push(run)))
            })?,
        )?;
        let script = self.clone();
        table.raw_set(
            "task",
            lua.create_function(move |_, run: Function| {
                Ok(script.register(|frame| frame.tasks.push(run)))
            })?,
        )?;
        let script = self.clone();
        table.raw_set(
            "cleanup",
            lua.create_function(move |_, run: Function| {
                Ok(script.register(|frame| frame.cleanups.push(run)))
            })?,
        )?;
        let script = self.clone();
        table.raw_set(
            "theme",
            lua.create_function(move |_, theme: Table| {
                let file = theme.raw_get("__file")?;
                theme.raw_set("__number", script.themes.add(file, &theme))
            })?,
        )?;
        table.raw_set("window", crate::window::native(self, lua)?)?;
        table.raw_set("extras", extras::native(self, lua)?)?;
        table.raw_set("documents", documents::native(self, lua)?)?;
        table.raw_set("settings", settings::native(self, lua)?)?;
        table.raw_set("language", language::native(self, lua)?)?;
        table.raw_set("toast", toasts::native(&self.notices, lua)?)?;
        let script = self.clone();
        table.raw_set(
            "stale",
            lua.create_function(move |_, (file, line): (String, u32)| {
                script.report(Problem::warning(
                    &Site { file, line },
                    "this state was read while the view was being built, so the view will not \
                     update when it changes. Wrap the value in function() return ... end, or call \
                     state:peek() if you only need the value it has now",
                ));
                Ok(())
            })?,
        )?;
        Ok(table)
    }
}

fn with_source<T>(value: &Value, pick: impl FnOnce(&Source) -> Option<T>) -> Option<T> {
    let Value::Table(table) = value else {
        return None;
    };
    let signal = is_ref(table).then(|| table.raw_get::<Option<AnyUserData>>("__signal"));
    let signal = signal?.ok()??;
    let signal = signal.borrow::<Signal>().ok()?;
    pick(&signal.source)
}

pub(crate) fn focused_value(value: &Value) -> Parsed<FocusedValue<Value>> {
    with_source(value, |source| match source {
        Source::Focused(value) => Some(value.clone()),
        _ => None,
    })
    .ok_or_else(|| "expected a value from ui.focusedValue()".to_owned())
}

pub(crate) fn gathered(value: &Value) -> Parsed<Gathered<Value>> {
    with_source(value, |source| match source {
        Source::Gathered(values) => Some(values.clone()),
        _ => None,
    })
    .ok_or_else(|| "expected a value from ui.gathered()".to_owned())
}

pub(crate) fn is_ref(table: &Table) -> bool {
    table.raw_get::<Option<bool>>("__ref").ok().flatten() == Some(true)
}

pub(crate) fn site_of(table: &Table) -> Site {
    Site {
        file: table.raw_get("__file").unwrap_or_default(),
        line: table.raw_get("__line").unwrap_or_default(),
    }
}
