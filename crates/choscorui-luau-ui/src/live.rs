use crate::parse::{Parsed, kind_of};
use crate::problem::{Problem, Site};
use crate::script::{Phase, Script, is_ref};
use choscorui::compose::view::{Binding, Live};
use choscorui_luau::Failure;
use choscorui_luau::mlua::{Function, IntoLua, IntoLuaMulti, Table, Value};
use std::cell::RefCell;
use std::rc::Rc;

enum Source {
    Fixed(Value),
    Function(Function),
    State(Table),
}

impl Source {
    fn of(value: &Value) -> Self {
        match value {
            Value::Function(function) => Self::Function(function.clone()),
            Value::Table(table) if is_ref(table) => Self::State(table.clone()),
            value => Self::Fixed(value.clone()),
        }
    }

    fn read(&self, script: &Script) -> Result<Value, Problem> {
        match self {
            Self::Fixed(value) => Ok(value.clone()),
            Self::Function(function) => script.call(Phase::Live, function, ()),
            Self::State(state) => {
                let _phase = script.enter(Phase::Live);
                state
                    .get("value")
                    .map_err(|error| Problem::from(&Failure::from_error(&error)))
            }
        }
    }
}

#[derive(Clone)]
pub(crate) struct Place {
    pub script: Rc<Script>,
    pub site: Site,
    pub what: Rc<str>,
}

impl Place {
    pub fn new(script: &Rc<Script>, site: Site, what: impl Into<Rc<str>>) -> Self {
        Self {
            script: script.clone(),
            site,
            what: what.into(),
        }
    }

    pub fn part(&self, name: &str) -> Self {
        Self {
            what: format!("{}: {name}", self.what).into(),
            ..self.clone()
        }
    }

    pub fn problem(&self, message: impl std::fmt::Display) -> Problem {
        Problem::error(&self.site, format!("{}: {message}", self.what))
    }

    pub fn report(&self, message: impl std::fmt::Display) {
        self.script.report(self.problem(message));
    }

    pub fn or_report<T>(&self, result: Parsed<T>) -> Option<T> {
        result.map_err(|message| self.report(message)).ok()
    }

    pub fn live<T: Clone + 'static>(
        &self,
        value: &Value,
        fallback: T,
        parse: impl Fn(&Value) -> Parsed<T> + 'static,
    ) -> Live<T> {
        self.live_with(Source::of(value), fallback, false, parse)
    }

    pub fn themed<T: Clone + 'static>(
        &self,
        value: &Value,
        fallback: T,
        parse: impl Fn(&Value) -> Parsed<T> + 'static,
    ) -> Live<T> {
        self.live_with(Source::of(value), fallback, true, parse)
    }

    fn live_with<T: Clone + 'static>(
        &self,
        source: Source,
        fallback: T,
        always: bool,
        parse: impl Fn(&Value) -> Parsed<T> + 'static,
    ) -> Live<T> {
        if let (Source::Fixed(value), false) = (&source, always) {
            return Live::Value(self.or_report(parse(value)).unwrap_or(fallback));
        }
        let place = self.clone();
        let last = RefCell::new(fallback);
        Live::Computed(Rc::new(move || {
            match source.read(&place.script) {
                Ok(value) => {
                    if let Some(value) = place.or_report(parse(&value)) {
                        *last.borrow_mut() = value;
                    }
                }
                Err(problem) => place.script.report(problem),
            }
            last.borrow().clone()
        }))
    }

    pub fn binding<T, W>(
        &self,
        value: &Value,
        fallback: T,
        parse: impl Fn(&Value) -> Parsed<T> + 'static,
        write: impl Fn(T) -> W + 'static,
    ) -> Option<Binding<T>>
    where
        T: Clone + PartialEq + 'static,
        W: IntoLua + 'static,
    {
        let Value::Table(state) = value else {
            self.report(needs_state(value));
            return None;
        };
        if !is_ref(state) {
            self.report(needs_state(value));
            return None;
        }
        let read = self.live(value, fallback, parse);
        let state = state.clone();
        let script = self.script.clone();
        Some(Binding::new(
            move || read.get(),
            move |value| {
                let _phase = script.enter(Phase::Action);
                let result = state.set("value", write(value));
                if let Err(error) = result {
                    script.fail(&error);
                }
            },
        ))
    }

    pub fn action(&self, value: &Value) -> Rc<dyn Fn()> {
        let handler = self.handler::<()>(value);
        Rc::new(move || handler(()))
    }

    pub fn handler<A: IntoLuaMulti + 'static>(&self, value: &Value) -> Rc<dyn Fn(A)> {
        let Value::Function(action) = value else {
            self.report(format!(
                "expected a function to run, got a {}{}",
                kind_of(value),
                if matches!(value, Value::Nil) {
                    "; write function() ... end, without calling it"
                } else {
                    ""
                }
            ));
            return Rc::new(|_| ());
        };
        let action = action.clone();
        let script = self.script.clone();
        Rc::new(move |args| script.act(&action, args))
    }
}

fn needs_state(value: &Value) -> String {
    format!(
        "expected a state, got a {}. The control writes to it, so pass the state itself, without \
         .value",
        kind_of(value)
    )
}
