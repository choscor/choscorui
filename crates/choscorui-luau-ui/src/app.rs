use crate::desktop::{self, Desktop, Reactions};
use crate::live::Place;
use crate::logs::Logs;
use crate::node::build;
use crate::parse::{self, check_fields, field};
use crate::problem::{Problem, Site};
use crate::script::{Host, Phase, Script, site_of};
use crate::theme::Sheet;
use crate::watch::Watched;
use crate::window;
use choscorui::compose::Subscription;
use choscorui::compose::view::{AnyView, Cx, Env, Live, View, ViewError, ViewHost};
use choscorui::controls::{EstimatedText, TextMeasure};
use choscorui::core::{DesignTokens, Log, RecipeSet, Size, SystemAppearance, WindowStyle};
use choscorui::{App, AppContext, AppError, CloseReply, Scene, Waker, WindowOptions};
use choscorui_luau::mlua::{Function, Table, Value};
use choscorui_luau::{Module, Permissions, Runtime, RuntimeBuilder, RuntimeError};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

const WIDTH: f64 = 800.0;
const HEIGHT: f64 = 600.0;

#[derive(Debug)]
pub enum LuauAppError {
    NoFile(PathBuf),
    Runtime(RuntimeError),
    Script(Problem),
    App(AppError),
}

impl std::fmt::Display for LuauAppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoFile(path) => write!(f, "{} is not a file", path.display()),
            Self::Runtime(RuntimeError::Load(failure)) => Problem::from(failure).fmt(f),
            Self::Runtime(error) => error.fmt(f),
            Self::Script(problem) => problem.fmt(f),
            Self::App(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for LuauAppError {}

impl From<RuntimeError> for LuauAppError {
    fn from(error: RuntimeError) -> Self {
        Self::Runtime(error)
    }
}

impl From<AppError> for LuauAppError {
    fn from(error: AppError) -> Self {
        Self::App(error)
    }
}

type OnProblem = Rc<dyn Fn(&Problem)>;

struct Engine {
    runtime: Runtime,
    on_problem: OnProblem,
}

impl Host for Engine {
    fn runtime(&self) -> &Runtime {
        &self.runtime
    }

    fn report(&self, problem: Problem) {
        (self.on_problem)(&problem);
    }
}

pub struct LuauAppBuilder {
    runtime: RuntimeBuilder,
    on_problem: OnProblem,
    watch: bool,
    identifier: Option<String>,
    log: Option<Log>,
}

impl LuauAppBuilder {
    #[must_use]
    pub fn module(mut self, module: Module) -> Self {
        self.runtime = self.runtime.module(module);
        self
    }

    #[must_use]
    pub fn permissions(mut self, permissions: Permissions) -> Self {
        self.runtime = self.runtime.permissions(permissions);
        self
    }

    #[must_use]
    pub fn identifier(mut self, identifier: &str) -> Self {
        self.runtime = self.runtime.identifier(identifier);
        self.identifier = Some(identifier.to_owned());
        self
    }

    #[must_use]
    pub fn log(mut self, log: Log) -> Self {
        self.log = Some(log);
        self
    }

    #[must_use]
    pub fn on_problem(mut self, on_problem: impl Fn(&Problem) + 'static) -> Self {
        self.on_problem = Rc::new(on_problem);
        self
    }

    #[must_use]
    pub fn watch_themes(mut self, watch: bool) -> Self {
        self.watch = watch;
        self
    }

    pub fn open(self, file: impl AsRef<Path>) -> Result<LuauApp, LuauAppError> {
        let file = file.as_ref();
        let path = file
            .canonicalize()
            .map_err(|_| LuauAppError::NoFile(file.to_owned()))?;
        let (Some(root), Some(name)) = (path.parent(), path.file_name()) else {
            return Err(LuauAppError::NoFile(file.to_owned()));
        };
        let reactive = choscorui::Runtime::new();
        let script = Script::new(reactive, root.to_owned());
        let native = script.clone();
        let waker: Arc<OnceLock<Waker>> = Arc::default();
        let wake = waker.clone();
        let on_problem = self.on_problem.clone();
        let desktop: Rc<Desktop> = Rc::default();
        let logs = Rc::new(Logs::new(self.log.clone()));
        let logged = logs.clone();
        let runtime = self
            .runtime
            .app_root(root)
            .module(Module::new(
                "ui",
                include_str!("../../choscorui-luau/luau/ui.luau"),
                move |runtime| native.native(runtime.lua()),
            ))
            .module(desktop::module(desktop.clone()))
            .on_wake(move || {
                if let Some(waker) = wake.get() {
                    waker.wake();
                }
            })
            .on_log(move |record| logged.write(record))
            .on_error(move |failure| on_problem(&Problem::from(failure)))
            .build()?;
        let engine = Rc::new(Engine {
            runtime,
            on_problem: self.on_problem,
        });
        let host: Rc<dyn Host> = engine.clone();
        script.set_host(Rc::downgrade(&host));
        let main = engine.runtime.load(name)?;
        let result = script
            .themes
            .record(|| engine.runtime.call::<Value>(&main, ()))
            .map_err(|failure| LuauAppError::Script(Problem::from(&failure)))?;
        let main = Site {
            file: name.to_string_lossy().into_owned(),
            line: 0,
        };
        let mut options = Options::parse(&script, &main, &result)?;
        if self.identifier.is_some() {
            options.id = self.identifier;
        }
        let watched = if self.watch {
            let files = script.themes.files().into_iter();
            files
                .filter(|file| *file != main.file)
                .map(|file| Watched::new(root, file))
                .collect()
        } else {
            Vec::new()
        };
        let themed = follow_theme(&script, &options);
        Ok(LuauApp {
            engine,
            script,
            options,
            waker,
            watched: RefCell::new(watched),
            subscriptions: RefCell::new(themed.into_iter().collect()),
            desktop,
            log: self.log,
            logs,
        })
    }
}

fn follow_theme(script: &Rc<Script>, options: &Options) -> Option<Subscription> {
    let theme = options.theme.clone()?;
    let look = script.look.clone();
    Some(script.reactive.effect(move || {
        if let Some(sheet) = theme.get() {
            choscorui::Runtime::untracked(|| look.set(sheet));
        }
    }))
}

struct Options {
    title: Live<String>,
    size: Size,
    id: Option<String>,
    style: WindowStyle,
    theme: Option<Live<Option<Sheet>>>,
    on_close: Option<Function>,
    reactions: Reactions,
    developer_tools: bool,
    body: Function,
}

impl Options {
    fn parse(script: &Rc<Script>, main: &Site, result: &Value) -> Result<Self, LuauAppError> {
        let app = match result {
            Value::Table(table) => table.raw_get::<Option<Table>>("__app").ok().flatten(),
            _ => None,
        };
        let (Value::Table(table), Some(content)) = (result, app) else {
            return Err(LuauAppError::Script(Problem::error(
                main,
                "the main file must return ui.App({ title = ..., body = ... })",
            )));
        };
        let place = Place::new(script, site_of(table), "App");
        let fail = |message: String| LuauAppError::Script(place.problem(message));
        let known = [
            "title",
            "width",
            "height",
            "minWidth",
            "minHeight",
            "id",
            "theme",
            "onClose",
            "onNotification",
            "onSleep",
            "onWake",
            "developerTools",
            "window",
            "body",
        ];
        for problem in check_fields("option", &content, &known) {
            place.report(problem);
        }
        let size = |name, fallback| {
            field(&content, name, parse::length)
                .map(|size| size.unwrap_or(fallback))
                .map_err(fail)
        };
        let Ok(Value::Function(body)) = content.raw_get::<Value>("body") else {
            return Err(fail(
                "body must be a function that returns a view".to_owned(),
            ));
        };
        let title = content.raw_get("title").unwrap_or(Value::Nil);
        if title.is_nil() {
            return Err(fail("the app needs a title".to_owned()));
        }
        let theme = match content.raw_get("theme").unwrap_or(Value::Nil) {
            Value::Nil => None,
            theme => {
                let themes = script.clone();
                Some(place.part("theme").themed(&theme, None, move |value| {
                    let Value::Table(theme) = value else {
                        return Err("expected the result of ui.Theme({ ... })".to_owned());
                    };
                    Ok(themes.sheet(theme))
                }))
            }
        };
        let limits = WindowStyle {
            minimum: Size::new(size("minWidth", 0.0)?, size("minHeight", 0.0)?),
            ..WindowStyle::default()
        };
        let style = field(&content, "window", |value| {
            window::restyle(limits.clone(), value)
        })
        .map_err(fail)?;
        Ok(Self {
            style: style.unwrap_or(limits),
            title: place.part("title").live(&title, String::new(), parse::text),
            size: Size::new(size("width", WIDTH)?, size("height", HEIGHT)?),
            id: field(&content, "id", parse::text).map_err(fail)?,
            theme,
            on_close: field(&content, "onClose", parse::function).map_err(fail)?,
            reactions: Reactions {
                on_notification: field(&content, "onNotification", parse::function)
                    .map_err(fail)?,
                on_sleep: field(&content, "onSleep", parse::function).map_err(fail)?,
                on_wake: field(&content, "onWake", parse::function).map_err(fail)?,
            },
            developer_tools: field(&content, "developerTools", parse::boolean)
                .map_err(fail)?
                .unwrap_or(false),
            body,
        })
    }
}

struct Root {
    script: Rc<Script>,
    desktop: Rc<Desktop>,
    reactions: Reactions,
    body: Function,
}

impl View for Root {
    fn body(&self, cx: &mut Cx) -> impl View {
        *self.script.window.borrow_mut() = Some(cx.env().window().clone());
        self.desktop.attach(cx, &self.script, &self.reactions);
        build(&self.script, Phase::Build, &self.body, ())
    }
}

pub struct LuauApp {
    engine: Rc<Engine>,
    script: Rc<Script>,
    options: Options,
    waker: Arc<OnceLock<Waker>>,
    watched: RefCell<Vec<Watched>>,
    subscriptions: RefCell<Vec<Subscription>>,
    desktop: Rc<Desktop>,
    log: Option<Log>,
    logs: Rc<Logs>,
}

impl Drop for LuauApp {
    fn drop(&mut self) {
        for subscription in self.subscriptions.take() {
            self.script.reactive.unsubscribe(subscription);
        }
    }
}

impl LuauApp {
    pub fn builder() -> LuauAppBuilder {
        LuauAppBuilder {
            runtime: Runtime::builder(),
            on_problem: Rc::new(print_problem),
            watch: false,
            identifier: None,
            log: None,
        }
    }

    pub fn runtime(&self) -> &Runtime {
        &self.engine.runtime
    }

    pub fn title(&self) -> String {
        self.options.title.get()
    }

    pub fn tokens(&self) -> DesignTokens {
        self.script.look.tokens()
    }

    fn root(&self) -> Root {
        Root {
            script: self.script.clone(),
            desktop: self.desktop.clone(),
            reactions: self.options.reactions.clone(),
            body: self.options.body.clone(),
        }
    }

    pub fn update(&self) -> bool {
        self.reload_themes();
        self.script.settle();
        self.engine.runtime.poll();
        self.script.settle();
        self.desktop.show_dialogs(&self.engine.runtime);
        self.desktop.finish_closing();
        self.script.restyled()
    }

    fn reload_themes(&self) {
        for watched in self.watched.borrow_mut().iter_mut() {
            if !watched.changed() {
                continue;
            }
            self.script.themes.restart(&watched.file);
            let loaded = self.engine.runtime.load(&watched.file);
            let ran = loaded.map_err(LuauAppError::from).and_then(|load| {
                self.script
                    .themes
                    .record(|| self.engine.runtime.call::<Value>(&load, ()))
                    .map_err(|failure| LuauAppError::Script(Problem::from(&failure)))
            });
            match ran {
                Ok(_) => self.script.themes_changed(),
                Err(LuauAppError::Runtime(RuntimeError::Load(failure))) => {
                    self.engine.report(Problem::from(&failure));
                }
                Err(error) => self.engine.report(match error {
                    LuauAppError::Script(problem) => problem,
                    other => Problem::error(&Site::default(), other.to_string()),
                }),
            }
        }
    }

    pub fn request_close(&self) -> CloseReply {
        let Some(ask) = &self.options.on_close else {
            return CloseReply::Close;
        };
        self.desktop.ask_to_close(&self.script, ask);
        if let Some(waker) = self.waker.get() {
            waker.wake();
        }
        CloseReply::Keep
    }

    fn follow(&self, appearance: impl Fn() -> SystemAppearance + 'static) {
        let look = self.script.look.clone();
        let subscription = self.script.reactive.effect(move || {
            let scheme = appearance().scheme;
            choscorui::Runtime::untracked(|| look.follow(scheme));
        });
        self.subscriptions.borrow_mut().push(subscription);
    }

    pub fn headless(self) -> Headless {
        self.headless_in(Env::default())
    }

    pub fn headless_in(self, env: Env) -> Headless {
        let system = env.clone();
        self.follow(move || system.system_appearance());
        self.logs.open(self.log.clone().unwrap_or_default());
        let mut host = ViewHost::new(
            self.options.size,
            self.tokens(),
            env,
            self.script.reactive.clone(),
            Rc::new(EstimatedText) as Rc<dyn TextMeasure>,
        );
        for (kind, recipe) in self.script.look.recipes() {
            host.styles_mut()
                .set_recipe(RecipeSet::DEFAULT, kind, recipe);
        }
        host.allow_inspector(self.options.developer_tools);
        host.mount(self.root());
        host.layout();
        Headless { host, app: self }
    }

    pub fn run(self) -> Result<(), LuauAppError> {
        self.drive(None)
    }

    pub fn run_for(self, time: Duration) -> Result<(), LuauAppError> {
        self.drive(Some(time))
    }

    fn drive(self, limit: Option<Duration>) -> Result<(), LuauAppError> {
        let app = Rc::new(self);
        let script = &app.script;
        let options = &app.options;
        let window =
            WindowOptions::new(options.title.get(), options.size.width, options.size.height)
                .styled(|style| *style = options.style.clone());
        let (rooted, asked) = (app.clone(), app.clone());
        let scene = Scene::new(window, move || rooted.root())
            .title(options.title.clone())
            .on_close_request(move || asked.request_close());
        let look = script.look.clone();
        let (ticking, reporting) = (app.clone(), app.engine.clone());
        let shell = App::with_runtime(script.reactive.clone());
        let system = shell.system_appearance();
        app.follow(move || system.get());
        let mut shell = shell
            .tokens(move || look.tokens())
            .developer_tools(options.developer_tools)
            .on_error(move |_, error| reporting.report(view_problem(error)))
            .on_tick(move |context: &mut AppContext| {
                if ticking.update() {
                    for window in context.windows() {
                        if let Some(host) = context.host(window) {
                            host.restyle();
                        }
                    }
                }
            })
            .scene(scene);
        for (kind, recipe) in script.look.recipes() {
            shell = shell.recipe(kind, recipe);
        }
        if let Some(id) = &options.id {
            shell = shell.id(id);
        }
        if let Some(log) = &app.log {
            shell = shell.log(log.clone());
        }
        let mut context = shell.start()?;
        app.logs.open(context.log().clone());
        let _ = app.waker.set(context.waker());
        context.waker().wake();
        let started = Instant::now();
        while context.pump() {
            if limit.is_some_and(|limit| started.elapsed() >= limit) {
                context.quit();
            }
        }
        match context.take_error() {
            Some(error) => Err(error.into()),
            None => Ok(()),
        }
    }
}

fn view_problem(error: &ViewError) -> Problem {
    Problem::error(&Site::default(), error.to_string())
}

pub fn print_problem(problem: &Problem) {
    let kind = match problem.severity {
        crate::Severity::Warning => "warning",
        crate::Severity::Error => "error",
    };
    eprintln!("{kind}: {problem}");
    if let Some(traceback) = &problem.traceback {
        for line in traceback.lines() {
            eprintln!("    {line}");
        }
    }
}

pub struct Headless {
    host: ViewHost,
    app: LuauApp,
}

impl Headless {
    pub fn host(&mut self) -> &mut ViewHost {
        &mut self.host
    }

    pub fn app(&self) -> &LuauApp {
        &self.app
    }

    pub fn update(&mut self) {
        let restyled = self.app.update();
        self.host.set_tokens(self.app.tokens());
        if restyled {
            self.host.restyle();
        }
        self.host.flush();
        self.host.layout();
        for error in self.host.take_errors() {
            self.app.engine.report(view_problem(&error));
        }
    }

    pub fn close(mut self) -> LuauApp {
        self.host
            .mount(AnyView::new(choscorui::compose::view::Empty));
        self.update();
        self.app
    }
}
