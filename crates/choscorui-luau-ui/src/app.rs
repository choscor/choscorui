use crate::desktop::{self, Desktop, Reactions};
use crate::documents::{Format, Paper};
use crate::language::{Language, Translations};
use crate::live::Place;
use crate::logs::Logs;
use crate::node::build;
use crate::parse::{self, check_fields, field};
use crate::problem::{Problem, Site};
use crate::reload::Code;
use crate::script::{Host, Phase, Script, site_of};
use crate::theme::Sheet;
use crate::trays::{self, Tray};
use crate::windows::{FRAME, Frame, MAIN, Windows};
use choscorui::compose::Subscription;
use choscorui::compose::view::{
    AnyView, Branch, CommandMenu, Cx, Document, Env, Live, Storage, View, ViewError, ViewExt,
    ViewHost, WindowActions,
};
use choscorui::controls::{EstimatedText, TextMeasure};
use choscorui::core::{
    DesignTokens, Log, RecipeSet, SettingsSchema, Size, SystemAppearance, WindowState,
};
use choscorui::{App, AppContext, AppError, CloseReply, Documents, Openings, Property, Scene};
use choscorui_luau::mlua::{Function, Table, Value};
use choscorui_luau::{Module, Permissions, Runtime, RuntimeBuilder, RuntimeError};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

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

pub(crate) struct Engine {
    pub runtime: Runtime,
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
    version: Option<String>,
    logs_problems: bool,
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
    pub fn version(mut self, version: &str) -> Self {
        self.version = Some(version.to_owned());
        self
    }

    #[must_use]
    pub fn log_problems(mut self) -> Self {
        self.logs_problems = true;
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
    pub fn watch(mut self, watch: bool) -> Self {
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
        let script = Script::new(reactive, root.to_owned(), self.watch);
        let native = script.clone();
        let wake = script.windows.waker.clone();
        let desktop = Rc::new(Desktop::new(self.version));
        let logs = Rc::new(Logs::new(self.log.clone()));
        let logged = logs.clone();
        let on_problem: OnProblem = if self.logs_problems {
            let logs = logs.clone();
            Rc::new(move |problem| logs.write_problem(problem))
        } else {
            self.on_problem
        };
        let reported = on_problem.clone();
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
            .on_error(move |failure| reported(&Problem::from(failure)))
            .build()?;
        let engine = Rc::new(Engine {
            runtime,
            on_problem,
        });
        let host: Rc<dyn Host> = engine.clone();
        script.set_host(Rc::downgrade(&host));
        let code = Code {
            main: name.to_string_lossy().into_owned(),
            identifier: self.identifier,
            starts: script.reactive.property(0),
            watched: RefCell::default(),
        };
        let options = code.start(&engine.runtime, &script)?;
        let app = LuauApp {
            engine,
            script,
            options: Rc::new(RefCell::new(Rc::new(options))),
            code,
            themed: Cell::default(),
            subscriptions: RefCell::default(),
            desktop,
            log: self.log,
            logs,
        };
        app.follow_options();
        app.prepare_documents();
        Ok(app)
    }
}

pub(crate) struct Options {
    pub reactions: RefCell<Reactions>,
    pub frame: Frame,
    pub documents: Option<Format>,
    pub id: Option<String>,
    pub theme: Option<Live<Option<Sheet>>>,
    pub translations: Rc<Translations>,
    menus: Option<Live<Vec<CommandMenu>>>,
    pub trays: Option<Live<Vec<Tray>>>,
    pub dock_menu: Option<CommandMenu>,
    pub in_dock: Option<Live<bool>>,
    on_quit: Option<Function>,
    stay_open: bool,
    developer_tools: bool,
}

impl Options {
    pub fn parse(script: &Rc<Script>, main: &Site, result: &Value) -> Result<Self, LuauAppError> {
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
        let known = [&FRAME[..], &OWN].concat();
        for problem in check_fields("option", &content, &known) {
            place.report(problem);
        }
        if content.raw_get("title").unwrap_or(Value::Nil).is_nil() {
            return Err(fail("the app needs a title".to_owned()));
        }
        let documents = Format::of(&content).map_err(fail)?;
        let body = match &documents {
            Some(format) => Value::Function(format.body.clone()),
            None => content.raw_get("body").unwrap_or(Value::Nil),
        };
        let frame = Frame::parse(&place, &content, body).map_err(fail)?;
        let given = |name: &str| {
            Some(content.raw_get(name).unwrap_or(Value::Nil)).filter(|value| !value.is_nil())
        };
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
        let run = |name| field(&content, name, parse::function).map_err(fail);
        let on = |name| {
            let on = field(&content, name, parse::boolean).map_err(fail)?;
            Ok::<_, LuauAppError>(on == Some(true))
        };
        Ok(Self {
            frame,
            documents,
            id: field(&content, "id", parse::text).map_err(fail)?,
            theme,
            translations: Rc::new(Translations::parse(&place, &content).map_err(fail)?),
            menus: given("menus").map(|menus| trays::bar(&place, &menus)),
            trays: given("trays").map(|items| trays::trays(&place, &items)),
            dock_menu: given("dockMenu").map(|menu| trays::dock(&place, menu)),
            in_dock: given("showInDock")
                .map(|on| place.part("showInDock").live(&on, true, parse::boolean)),
            on_quit: run("onQuit")?,
            reactions: RefCell::new(Reactions {
                on_notification: run("onNotification")?,
                on_open: run("onOpen")?,
                on_sleep: run("onSleep")?,
                on_wake: run("onWake")?,
                on_activate: run("onActivate")?,
                on_deactivate: run("onDeactivate")?,
            }),
            stay_open: on("stayOpen")?,
            developer_tools: on("developerTools")?,
        })
    }
}

const OWN: [&str; 18] = [
    "documents",
    "id",
    "theme",
    "locale",
    "translations",
    "menus",
    "trays",
    "dockMenu",
    "showInDock",
    "stayOpen",
    "onQuit",
    "onNotification",
    "onOpen",
    "onSleep",
    "onWake",
    "onActivate",
    "onDeactivate",
    "developerTools",
];

pub(crate) struct Root {
    pub number: u64,
    pub document: Option<Document<Value>>,
    pub script: Rc<Script>,
    pub desktop: Rc<Desktop>,
    pub options: Live<Rc<Options>>,
    pub starts: Property<u64>,
}

impl View for Root {
    fn body(&self, cx: &mut Cx) -> impl View {
        Windows::attach(&self.script, cx, self.number);
        self.desktop.attach(cx, &self.script, &self.options);
        let (script, options) = (self.script.clone(), self.options.clone());
        let starts = self.starts.clone();
        let (number, document) = (self.number, self.document.clone());
        let (notices, answering) = (script.notices.clone(), script.clone());
        Branch::new(
            move || starts.get(),
            move |_| {
                let options = choscorui::Runtime::untracked(|| options.get());
                let body = options.frame.body.clone();
                let paper = document.clone().map(|document| {
                    let script = Rc::downgrade(&script);
                    (Paper { document, script }, number)
                });
                match paper {
                    Some(paper) => build(&script, Phase::Build, &body, paper),
                    None => build(&script, Phase::Build, &body, ()),
                }
            },
        )
        .toast_stack(notices.queue.clone(), move |message| {
            notices.answered(&answering, message);
        })
    }
}

pub struct LuauApp {
    pub(crate) engine: Rc<Engine>,
    pub(crate) script: Rc<Script>,
    pub(crate) options: Rc<RefCell<Rc<Options>>>,
    pub(crate) code: Code,
    pub(crate) themed: Cell<Option<Subscription>>,
    subscriptions: RefCell<Vec<Subscription>>,
    pub(crate) desktop: Rc<Desktop>,
    log: Option<Log>,
    logs: Rc<Logs>,
}

impl Drop for LuauApp {
    fn drop(&mut self) {
        for subscription in self
            .subscriptions
            .take()
            .into_iter()
            .chain(self.themed.take())
            .chain(self.desktop.stop_following())
        {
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
            version: None,
            logs_problems: false,
            log: None,
        }
    }

    pub fn runtime(&self) -> &Runtime {
        &self.engine.runtime
    }

    pub fn title(&self) -> String {
        self.options().frame.title.get()
    }

    pub fn tokens(&self) -> DesignTokens {
        self.script.look.tokens()
    }

    fn options(&self) -> Rc<Options> {
        self.options.borrow().clone()
    }

    pub(crate) fn live_options(&self) -> Live<Rc<Options>> {
        let (starts, options) = (self.code.starts.clone(), self.options.clone());
        Live::Computed(Rc::new(move || {
            starts.with(|_| ());
            options.borrow().clone()
        }))
    }

    pub fn menus(&self) -> Vec<CommandMenu> {
        match &self.live_options().get().menus {
            Some(menus) => menus.get(),
            None => {
                let [app, edit, window] = CommandMenu::standard();
                let file = self.script.documents.get().map(Documents::file_menu);
                [Some(app), file, Some(edit), Some(window)]
                    .into_iter()
                    .flatten()
                    .collect()
            }
        }
    }

    fn scene(self: &Rc<Self>) -> Scene {
        let (rooted, titled, asked) = (self.clone(), self.clone(), self.clone());
        self.options()
            .frame
            .scene(move || rooted.root())
            .title(move || titled.live_options().get().frame.title.get())
            .on_close_request(move || asked.request_close())
    }

    fn root(&self) -> Root {
        Root {
            number: MAIN,
            document: None,
            script: self.script.clone(),
            desktop: self.desktop.clone(),
            options: self.live_options(),
            starts: self.code.starts.clone(),
        }
    }

    pub fn update(&self) -> bool {
        self.reload();
        self.script.settle();
        self.engine.runtime.poll();
        self.script.settle();
        self.desktop.show_dialogs(&self.engine.runtime);
        self.script.windows.finish_closing();
        self.script.restyled()
    }

    pub fn request_close(&self) -> CloseReply {
        let options = self.options();
        let ask = options.frame.on_close.as_ref();
        self.script.windows.ask(&self.script, MAIN, ask)
    }

    pub fn request_quit(&self) -> CloseReply {
        let options = self.options();
        let ask = options.on_quit.as_ref();
        self.script.windows.ask_to_quit(&self.script, ask)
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

    pub fn headless_in(self, mut env: Env) -> Headless {
        Language::speak(&self.script, &mut env);
        let storage = env.storage().cloned();
        let storage = storage.unwrap_or_else(|| Storage::in_memory(SettingsSchema::new(1)));
        env.set_storage(storage.clone());
        let openings = Openings::default();
        env.set_value(openings.clone());
        let system = env.clone();
        self.follow(move || system.system_appearance());
        self.logs.open(self.log.clone().unwrap_or_default());
        let mut host = ViewHost::new(
            self.options().frame.size,
            self.tokens(),
            env,
            self.script.reactive.clone(),
            Rc::new(EstimatedText) as Rc<dyn TextMeasure>,
        );
        for (kind, recipe) in self.script.look.recipes() {
            host.styles_mut()
                .set_recipe(RecipeSet::DEFAULT, kind, recipe);
        }
        host.allow_inspector(self.options().developer_tools);
        match self.script.documents.get() {
            Some(documents) => {
                documents.restore(&self.script.reactive, &storage);
                host.mount(documents.blank().view());
            }
            None => host.mount(self.root()),
        }
        host.layout();
        Headless {
            host,
            app: self,
            openings,
        }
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
        let options = app.options();
        if script.documents.get().is_none() {
            let main = Rc::downgrade(&app);
            script
                .windows
                .set_main(move || main.upgrade().map(|app| app.scene()));
        }
        let (asked, menus) = (app.clone(), app.clone());
        let look = script.look.clone();
        let (ticking, reporting) = (app.clone(), app.engine.clone());
        let mut env = Env::default();
        Language::speak(script, &mut env);
        let shell = App::with_runtime(script.reactive.clone()).env(env);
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
            .on_quit_request(move || asked.request_quit())
            .commands(move || menus.menus());
        shell = match script.documents.get() {
            Some(documents) => shell.documents(documents),
            None => shell.scene(app.scene()),
        };
        for (kind, recipe) in script.look.recipes() {
            shell = shell.recipe(kind, recipe);
        }
        if options.stay_open {
            shell = shell.stay_open();
        }
        if let Some(id) = &options.id {
            shell = shell.id(id);
        }
        if let Some(log) = &app.log {
            shell = shell.log(log.clone());
        }
        let mut context = shell.start()?;
        app.logs.open(context.log().clone());
        let _ = script.windows.waker.set(context.waker());
        context.waker().wake();
        let started = Instant::now();
        while context.pump() {
            if limit.is_some_and(|limit| started.elapsed() >= limit) {
                context.quit();
            }
        }
        context.finish().map_err(Into::into)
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
    openings: Openings,
}

impl Headless {
    pub fn host(&mut self) -> &mut ViewHost {
        &mut self.host
    }

    pub fn opened(&self) -> Vec<Scene> {
        self.openings.take()
    }

    pub fn mount(&self, scene: &Scene, mut env: Env) -> ViewHost {
        let options = scene.options();
        env.set_window(WindowActions::tracking(
            options.style().clone(),
            WindowState::default(),
        ));
        let mut host = ViewHost::new(
            Size::new(options.width(), options.height()),
            self.app.tokens(),
            env,
            self.app.script.reactive.clone(),
            Rc::new(EstimatedText) as Rc<dyn TextMeasure>,
        );
        host.mount(scene.view());
        host.layout();
        host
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
