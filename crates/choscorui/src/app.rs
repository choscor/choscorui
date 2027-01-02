use crate::backend::{self, Platform};
use crate::context::{
    AppContext, CloseHandler, DesktopHook, ErrorHandler, Hook, Hooks, Look, Recipes,
};
use crate::diagnostics::{Session, default_log};
use crate::documents::{DocumentApp, Documents};
use crate::menus::{Commands, Menus};
use crate::{CloseReply, Scene, WindowId};
use choscorui_compose::view::{
    AppActions, CommandMenu, DocumentContent, Env, IntoLive, Live, Storage, View, ViewError,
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
    Disconnected,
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
            Self::Disconnected => f.write_str("the connection to the display server is lost"),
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
    commands: Option<Menus>,
    actions: AppActions,
    on_quit_request: Option<CloseHandler>,
    on_tick: Option<Hook>,
    on_desktop_event: Option<DesktopHook>,
    stay_open: bool,
    developer_tools: bool,
    documents: Option<Rc<dyn DocumentApp>>,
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
            developer_tools: false,
            documents: None,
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
    pub fn documents<C: DocumentContent>(mut self, documents: &Documents<C>) -> Self {
        documents.create();
        self.documents = Some(Rc::new(documents.clone()));
        self
    }

    #[must_use]
    pub fn commands(mut self, menus: impl Fn() -> Vec<CommandMenu> + 'static) -> Self {
        self.commands = Some(Box::new(menus));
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
    pub fn developer_tools(mut self, allowed: bool) -> Self {
        self.developer_tools = allowed;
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
        let platform = Platform::new(self.id.as_deref())?;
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
                    .then(|| {
                        let documents = self.documents.as_ref();
                        let first = self.scenes.first().cloned();
                        first.or_else(|| documents.map(|documents| documents.first()))
                    })
                    .flatten(),
                documents: self.documents.clone(),
            },
        );
        if let Some(documents) = &self.documents {
            documents.start(&context);
        }
        context.stay_open = self.stay_open;
        context.developer_tools = self.developer_tools;
        context.recipes = self.recipes;
        let commands = self.commands.unwrap_or_else(|| {
            let file = self.documents.clone();
            Box::new(move || {
                let [app, edit, window] = CommandMenu::standard();
                let file = file.iter().map(|documents| documents.menu());
                [app]
                    .into_iter()
                    .chain(file)
                    .chain([edit, window])
                    .collect()
            })
        });
        context.commands = Some(Commands::new(&context, commands));
        context.install_menu()?;
        for scene in self.scenes {
            context.open(scene)?;
        }
        if let Some(documents) = self.documents {
            documents.tick(&mut context);
        }
        Ok(context)
    }

    pub fn run(self) -> Result<(), AppError> {
        let mut context = self.start()?;
        while context.pump() {}
        context.finish()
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
    use crate::compose::view::Text;
    use crate::core::WindowOptions;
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
}
