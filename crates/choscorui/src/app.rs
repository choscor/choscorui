use crate::backend::{self, Platform};
use crate::context::{AppContext, Commands, ErrorHandler, Hook, Hooks, Root};
use crate::diagnostics::{Session, default_log};
use choscorui_compose::Runtime;
use choscorui_compose::view::{CommandMenu, Env, IntoLive, Live, Storage, View, ViewError};
use choscorui_core::{
    DesignTokens, Locale, Log, MenuError, SettingsSchema, Support, WindowOptions,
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

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct WindowId(pub(crate) u64);

pub struct Scene {
    pub(crate) options: WindowOptions,
    pub(crate) title: Option<Live<String>>,
    pub(crate) root: Root,
    pub(crate) restore: Option<String>,
}

impl Scene {
    pub fn new<V: View>(options: WindowOptions, root: impl Fn() -> V + 'static) -> Self {
        Self {
            options,
            title: None,
            root: Rc::new(move || root().into_any()),
            restore: None,
        }
    }

    #[must_use]
    pub fn title<M>(mut self, title: impl IntoLive<String, M>) -> Self {
        self.title = Some(title.into_live());
        self
    }

    #[must_use]
    pub fn restore_geometry(mut self, key: &str) -> Self {
        self.restore = Some(key.to_owned());
        self
    }
}

pub struct App {
    runtime: Runtime,
    env: Env,
    tokens: Live<DesignTokens>,
    scenes: Vec<Scene>,
    commands: Vec<CommandMenu>,
    on_tick: Option<Hook>,
    on_error: ErrorHandler,
    id: Option<String>,
    settings_path: Option<PathBuf>,
    schema: SettingsSchema,
    log: Option<Log>,
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

impl App {
    pub fn new() -> Self {
        Self {
            runtime: Runtime::new(),
            env: Env::new(Rc::default(), Locale::root()),
            tokens: Live::Value(DesignTokens::light()),
            scenes: Vec::new(),
            commands: Vec::new(),
            on_tick: None,
            on_error: Rc::new(|_, _| {}),
            id: None,
            settings_path: None,
            schema: SettingsSchema::new(1),
            log: None,
        }
    }

    pub fn runtime(&self) -> &Runtime {
        &self.runtime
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
        self.commands.extend(menus);
        self
    }

    #[must_use]
    pub fn on_tick(mut self, tick: impl Fn(&mut AppContext) + 'static) -> Self {
        self.on_tick = Some(Rc::new(tick));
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

    fn start_on(self, windows: Support) -> Result<AppContext, AppError> {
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
        env.set_services(platform.services());
        env.set_storage(storage.clone());
        let mut context = AppContext::new(
            session,
            platform,
            self.runtime,
            env,
            storage,
            self.tokens,
            Hooks {
                on_tick: self.on_tick,
                on_error: self.on_error,
            },
        );
        if !self.commands.is_empty() {
            context.commands = Some(Commands::new(&context, self.commands));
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
        match context.failure.take() {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }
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
}
