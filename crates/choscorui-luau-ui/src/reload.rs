use crate::app::{LuauApp, LuauAppError, Options};
use crate::problem::{Problem, Site};
use crate::script::{Host, Script};
use crate::watch::Watched;
use choscorui::Property;
use choscorui_luau::mlua::Value;
use choscorui_luau::{Runtime, RuntimeError};
use std::cell::RefCell;
use std::rc::Rc;

pub(crate) struct Code {
    pub main: String,
    pub identifier: Option<String>,
    pub starts: Property<u64>,
    pub watched: RefCell<Vec<Watched>>,
}

fn run(runtime: &Runtime, script: &Script, file: &str) -> Result<Value, LuauAppError> {
    let load = runtime.load(file)?;
    script
        .themes
        .record(|| runtime.call::<Value>(&load, ()))
        .map_err(|failure| LuauAppError::Script(Problem::from(&failure)))
}

fn is_theme(value: &Value) -> bool {
    matches!(value, Value::Table(table)
        if table.raw_get::<Option<usize>>("__number").ok().flatten().is_some())
}

impl Code {
    pub fn start(&self, runtime: &Runtime, script: &Rc<Script>) -> Result<Options, LuauAppError> {
        let result = run(runtime, script, &self.main);
        if script.kept.is_some() {
            self.watch(runtime);
        }
        let main = Site {
            file: self.main.clone(),
            line: 0,
        };
        let mut options = Options::parse(script, &main, &result?)?;
        if self.identifier.is_some() {
            options.id.clone_from(&self.identifier);
        }
        Ok(options)
    }

    fn watch(&self, runtime: &Runtime) {
        let mut watched = self.watched.borrow_mut();
        for file in runtime.files() {
            if !watched.iter().any(|known| known.path == file) {
                watched.push(Watched::new(file));
            }
        }
    }
}

impl LuauApp {
    pub(crate) fn follow_options(&self) {
        let options = self.options.borrow().clone();
        self.desktop.reactions.swap(&options.reactions);
        self.script.language.set(&options.translations);
        let themed = options.theme.clone().map(|theme| {
            let look = self.script.look.clone();
            self.script.reactive.effect(move || {
                if let Some(sheet) = theme.get() {
                    choscorui::Runtime::untracked(|| look.set(sheet));
                }
            })
        });
        if let Some(earlier) = self.themed.replace(themed) {
            self.script.reactive.unsubscribe(earlier);
        }
    }

    pub(crate) fn reload(&self) {
        let (runtime, script) = (&self.engine.runtime, &self.script);
        let changed: Vec<String> = self
            .code
            .watched
            .borrow_mut()
            .iter_mut()
            .filter_map(|file| file.changed().then(|| file.name(&script.root)))
            .collect();
        let mut restart = false;
        for file in changed {
            if file == self.code.main || !script.themes.has(&file) {
                restart = true;
                continue;
            }
            script.themes.restart(&file);
            match run(runtime, script, &file) {
                Ok(theme) if is_theme(&theme) => script.themes_changed(),
                Ok(_) => restart = true,
                Err(error) => self.report(error),
            }
        }
        if restart {
            self.restart();
        }
    }

    fn restart(&self) {
        let (runtime, script) = (&self.engine.runtime, &self.script);
        let start = || {
            script.themes.restart_all();
            runtime.restart(|| self.code.start(runtime, script))
        };
        let started = match &script.kept {
            Some(kept) => kept.restart(start),
            None => start(),
        };
        match started {
            Ok(options) => {
                *self.options.borrow_mut() = Rc::new(options);
                self.follow_options();
                script.windows.close_opened();
                self.code.starts.update(|starts| *starts += 1);
            }
            Err(error) => self.report(error),
        }
    }

    fn report(&self, error: LuauAppError) {
        self.engine.report(match error {
            LuauAppError::Script(problem) => problem,
            LuauAppError::Runtime(RuntimeError::Load(failure)) => Problem::from(&failure),
            other => Problem::error(&Site::default(), other.to_string()),
        });
    }
}
