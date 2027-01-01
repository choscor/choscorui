use crate::backend::{self, Platform};
use crate::context::{
    AppContext, CloseHandler, DesktopHook, ErrorHandler, Hook, Hooks, Look, Recipes,
};
use crate::diagnostics::{Session, default_log};
use crate::menus::Commands;
use crate::{CloseReply, Scene, WindowId};
use choscorui_compose::view::{
    AppActions, CommandMenu, Env, IntoLive, Live, Storage, View, ViewError,
};
use choscorui_compose::{Property, Runtime};
use choscorui_controls::{ControlKind, Recipe};
use choscorui_core::{
    BaseColor, DesignTokens, DesktopEvent, Locale, Log, MenuError, SettingsSchema, Support,
    SystemAppearance, WindowOptions,
};
use std::path::PathBuf;
use std::rc::Rc;

#[derive(Debug)]
#[non_exhaustive]
pub enum AppError {
    Unsupported,
    WrongThread,
    InvalidWindowOptions,
    Unavailable,
    Menu(MenuError),
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unsupported => f.write_str("no backend exists for this operating system"),
            Self::WrongThread => f.write_str("the application must start on the main thread"),
            Self::InvalidWindowOptions => {
                f.write_str("the window size must be positive and finite, and the title text")
            }
            Self::Unavailable => f.write_str("the native platform is unavailable"),
            Self::Menu(error) => write!(f, "menu error: {error}"),
        }
    }
}

impl std::error::Error for AppError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Menu(error) => Some(error),
            _ => None,
        }
    }
}

pub struct App {
    runtime: Runtime,
    env: Env,
    appearance: Property<SystemAppearance>,
    tokens: Live<DesignTokens>,
    scenes: Vec<Scene>,
    commands: Option<Vec<CommandMenu>>,
    actions: AppActions,
    on_quit_request: Option<CloseHandler>,
    on_tick: Option<Hook>,
    on_desktop_event: Option<DesktopHook>,
    stay_open: bool,
    on_error: ErrorHandler,
    id: Option<String>,
    settings_path: Option<PathBuf>,
    schema: SettingsSchema,
    log: Option<Log>,
    recipes: Recipes,
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

impl App {
    pub fn new() -> Self {
        Self::with_runtime(Runtime::new())
    }

    #[must_use]
    pub fn with_runtime(runtime: Runtime) -> Self {
        let appearance = runtime.property(SystemAppearance::default());
        let system = appearance.clone();
        Self {
            runtime,
            appearance,
            env: Env::new(Rc::default(), Locale::root()),
            tokens: Live::Computed(Rc::new(move || {
                DesignTokens::new(BaseColor::default(), system.get().scheme)
            })),
            scenes: Vec::new(),
            commands: None,
            actions: AppActions::new(&executable_name()),
            on_quit_request: None,
            on_tick: None,
            on_desktop_event: None,
            stay_open: false,
            on_error: Rc::new(|_, _| {}),
            id: None,
            settings_path: None,
            schema: SettingsSchema::new(1),
            log: None,
            recipes: Vec::new(),
        }
    }

    pub fn runtime(&self) -> &Runtime {
        &self.runtime
    }

    pub fn system_appearance(&self) -> Property<SystemAppearance> {
        self.appearance.clone()
    }

    #[must_use]
    pub fn env(mut self, env: Env) -> Self {
        self.env = env;
        self
    }

    #[must_use]
    pub fn tokens<M>(mut self, tokens: impl IntoLive<DesignTokens, M>) -> Self {
        self.tokens = tokens.into_live();
        self
    }

    #[must_use]
    pub fn recipe(mut self, kind: ControlKind, recipe: Rc<dyn Recipe>) -> Self {
        self.recipes.push((kind, recipe));
        self
    }

    #[must_use]
    pub fn window<V: View>(self, options: WindowOptions, root: impl Fn() -> V + 'static) -> Self {
        self.scene(Scene::new(options, root))
    }

    #[must_use]
    pub fn scene(mut self, scene: Scene) -> Self {
        self.scenes.push(scene);
        self
    }

    #[must_use]
    pub fn commands(mut self, menus: impl IntoIterator<Item = CommandMenu>) -> Self {
        self.commands.get_or_insert_default().extend(menus);
        self
    }

    #[must_use]
    pub fn name(mut self, name: &str) -> Self {
        self.actions = self.actions.named(name);
        self
    }

    pub fn actions(&self) -> AppActions {
        self.actions.clone()
    }

    #[must_use]
    pub fn on_quit_request(mut self, ask: impl Fn() -> CloseReply + 'static) -> Self {
        self.on_quit_request = Some(Rc::new(ask));
        self
    }

    #[must_use]
    pub fn on_tick(mut self, tick: impl Fn(&mut AppContext) + 'static) -> Self {
        self.on_tick = Some(Rc::new(tick));
        self
    }

    #[must_use]
    pub fn on_desktop_event(
        mut self,
        handler: impl Fn(&mut AppContext, &DesktopEvent) + 'static,
    ) -> Self {
        self.on_desktop_event = Some(Rc::new(handler));
        self
    }

    #[must_use]
    pub fn stay_open(mut self) -> Self {
        self.stay_open = true;
        self
    }

    #[must_use]
    pub fn on_error(mut self, handler: impl Fn(Option<WindowId>, &ViewError) + 'static) -> Self {
        self.on_error = Rc::new(handler);
        self
    }

    #[must_use]
    pub fn id(mut self, id: &str) -> Self {
        self.id = Some(id.to_owned());
        self
    }

    #[must_use]
    pub fn settings_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.settings_path = Some(path.into());
        self
    }

    #[must_use]
    pub fn settings_schema(mut self, schema: SettingsSchema) -> Self {
        self.schema = schema;
        self
    }

    #[must_use]
    pub fn log(mut self, log: Log) -> Self {
        self.log = Some(log);
        self
    }

    pub fn start(self) -> Result<AppContext, AppError> {
        self.start_on(backend::window_support())
    }

    pub(crate) fn start_on(self, windows: Support) -> Result<AppContext, AppError> {
        if windows != Support::Supported {
            return Err(AppError::Unsupported);
        }
        let log = self.log.unwrap_or_else(|| {
            let path = self.id.as_deref().and_then(choscorui_core::user_log_path);
            default_log(path.as_deref())
        });
        let session = Session::start(log.clone());
        let platform = Platform::new()?;
        let path = self.settings_path.or_else(|| {
            self.id
                .as_deref()
                .and_then(choscorui_core::user_settings_path)
        });
        let storage = match path {
            Some(path) => Storage::open(self.schema, path),
            None => Storage::in_memory(self.schema),
        };
        let mut env = self.env;
        env.set_log(log);
        env.set_app(self.actions);
        env.set_services(platform.services());
        if let Ok(appearance) = env.services().system_appearance() {
            self.appearance.set(appearance);
        }
        let appearance = self.appearance.clone();
        env.set_system_appearance(move || appearance.get());
        env.set_storage(storage.clone());
        let mut context = AppContext::new(
            session,
            platform,
            self.runtime,
            env,
            storage,
            Look {
                appearance: self.appearance,
                tokens: self.tokens,
            },
            Hooks {
                on_tick: self.on_tick,
                on_quit_request: self.on_quit_request,
                on_desktop_event: self.on_desktop_event,
                on_error: self.on_error,
                reopen: self
                    .stay_open
                    .then(|| self.scenes.first().cloned())
                    .flatten(),
            },
        );
        context.stay_open = self.stay_open;
        context.recipes = self.recipes;
        let commands = self
            .commands
            .unwrap_or_else(|| CommandMenu::standard().into());
        if !commands.is_empty() {
            context.commands = Some(Commands::new(&context, commands));
            context.install_menu()?;
        }
        for scene in self.scenes {
            context.open(scene)?;
        }
        Ok(context)
    }

    pub fn run(self) -> Result<(), AppError> {
        let mut context = self.start()?;
        while context.pump() {}
        Ok(())
    }
}

fn executable_name() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|path| Some(path.file_stem()?.to_string_lossy().into_owned()))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::{App, AppError};
    use crate::prelude::{Text, WindowOptions};
    use choscorui_core::BackendCapabilities;

    #[test]
    fn start_without_a_backend_is_unsupported() {
        let result = App::new()
            .window(WindowOptions::new("Hello", 320.0, 200.0), || {
                Text::new("Hello")
            })
            .start_on(BackendCapabilities::none("headless").multiple_windows);
        assert!(matches!(result, Err(AppError::Unsupported)));
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn a_run_logs_its_windows_and_view_errors() {
        use crate::prelude::ForEach;
        use choscorui_core::{Log, LogBuffer, LogLevel, LogSink, LogValue, Support};

        let buffer = LogBuffer::new(64);
        let log = Log::new([(
            LogLevel::Trace,
            Box::new(buffer.clone()) as Box<dyn LogSink>,
        )]);
        let mut app = App::new()
            .log(log)
            .window(WindowOptions::new("Hello", 320.0, 200.0), || {
                ForEach::new(|| vec![1, 1], |n| *n, |n| Text::new(n.to_string()))
            })
            .start_on(Support::Supported)
            .unwrap();
        let window = app.active().unwrap();
        app.pump();
        app.close(window);
        drop(app);
        let records = buffer.records();
        let find = |message: &str| {
            records
                .iter()
                .find(|record| record.message == message)
                .unwrap_or_else(|| panic!("no record {message}"))
        };
        assert_eq!(records[0].message, "app started");
        assert!(find("window opened").value("first_frame_ms").is_some());
        assert!(find("frame drawn").value("layout_ms").is_some());
        assert_eq!(
            find("window closed").value("frames"),
            Some(&LogValue::Integer(1))
        );
        let error = records
            .iter()
            .find(|record| record.target == "choscorui.view")
            .unwrap();
        assert_eq!(error.level, LogLevel::Error);
        assert!(error.message.contains("duplicate key"));
        assert_eq!(records.last().unwrap().message, "app stopped");
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn the_default_theme_follows_the_system() {
        use choscorui_core::{ColorScheme, Support, SystemAppearance};

        let app = App::new().window(WindowOptions::new("Hello", 320.0, 200.0), || {
            Text::new("Hello")
        });
        let system = app.system_appearance();
        let mut app = app.start_on(Support::Supported).unwrap();
        assert_eq!(app.tokens().scheme, ColorScheme::Light);
        system.set(SystemAppearance {
            scheme: ColorScheme::Dark,
            ..SystemAppearance::default()
        });
        assert!(app.pump());
        assert_eq!(app.tokens().scheme, ColorScheme::Dark);
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn a_window_and_the_app_ask_before_they_close() {
        use crate::CloseReply;
        use choscorui_compose::view::{Cx, Empty, View, WindowActions};
        use choscorui_core::Support;
        use std::cell::{Cell, RefCell};
        use std::rc::Rc;

        struct Draft(Rc<RefCell<Option<WindowActions>>>);

        impl View for Draft {
            fn body(&self, cx: &mut Cx) -> impl View {
                *self.0.borrow_mut() = Some(cx.env().window().clone());
                Empty
            }
        }

        let reply = Rc::new(Cell::new(CloseReply::Keep));
        let asked = Rc::new(Cell::new(0));
        let actions: Rc<RefCell<Option<WindowActions>>> = Rc::default();
        let (answer, count, slot) = (reply.clone(), asked.clone(), actions.clone());
        let options = WindowOptions::new("Draft", 320.0, 200.0);
        let app = App::new().scene(
            crate::Scene::new(options.clone(), move || Draft(slot.clone())).on_close_request(
                move || {
                    count.set(count.get() + 1);
                    answer.get()
                },
            ),
        );
        let quit = app.actions();
        let mut app = app
            .window(options, || Text::new("Other"))
            .start_on(Support::Supported)
            .unwrap();
        let [draft, other] = app.windows()[..] else {
            panic!("two windows")
        };
        let window = actions.borrow().clone().unwrap();

        window.request_close();
        quit.request_quit();
        assert!(app.pump());
        assert_eq!((app.windows().len(), asked.get()), (2, 2));
        quit.perform(crate::MenuRole::CloseWindow);
        assert!(app.pump());
        assert_eq!(app.windows(), [draft], "{other:?} has no question to ask");

        reply.set(CloseReply::Close);
        window.request_close();
        window.request_close();
        assert!(!app.pump());
        assert_eq!(asked.get(), 3);
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn a_quit_without_questions_stops_the_app() {
        use choscorui_core::Support;

        let app = App::new().window(WindowOptions::new("Hello", 320.0, 200.0), || {
            Text::new("Hello")
        });
        let actions = app.actions();
        let mut app = app.start_on(Support::Supported).unwrap();
        assert!(app.menu_bar().is_some_and(|menu| menu.menus().len() == 3));
        actions.request_quit();
        assert!(!app.pump());
    }
}
