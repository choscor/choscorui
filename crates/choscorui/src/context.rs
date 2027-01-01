use crate::backend::{NativeMenu, NativeWindow, Platform};
use crate::{AppError, Scene, WindowId};
use choscorui_compose::view::{AnyView, CommandMenu, Env, Live, Storage, ViewError, ViewHost};
use choscorui_compose::{LoweredMenus, Runtime, Subscription};
use choscorui_controls::TextMeasure;
use choscorui_core::{DesignTokens, MenuBarModel, MenuCommandId, MenuError, Services};
use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::time::{Duration, Instant};

const IDLE_WAIT: Duration = Duration::from_millis(250);
const FRAME_WAIT: Duration = Duration::from_millis(16);

pub(crate) type Root = Rc<dyn Fn() -> AnyView>;
pub(crate) type Hook = Rc<dyn Fn(&mut AppContext)>;
pub(crate) type ErrorHandler = Rc<dyn Fn(Option<WindowId>, &ViewError)>;

pub(crate) struct Commands {
    pending: Rc<RefCell<Option<Result<LoweredMenus, MenuError>>>>,
    current: Option<LoweredMenus>,
    pub(crate) native: Option<NativeMenu>,
    panics: usize,
    _subscription: Subscription,
}

impl Commands {
    pub(crate) fn new(context: &AppContext, menus: Vec<CommandMenu>) -> Self {
        let pending: Rc<RefCell<Option<Result<LoweredMenus, MenuError>>>> = Rc::default();
        let slot = pending.clone();
        let env = context.env.clone();
        let subscription = context.runtime.effect(move || {
            *slot.borrow_mut() = Some(LoweredMenus::lower(&menus, &env));
        });
        Self {
            pending,
            current: None,
            native: None,
            panics: 0,
            _subscription: subscription,
        }
    }
}

pub(crate) struct AppWindow {
    pub(crate) id: WindowId,
    pub(crate) native: NativeWindow,
    host: ViewHost,
    title: Option<Live<String>>,
    restore: Option<String>,
}

pub struct AppContext {
    pub(crate) platform: Platform,
    pub(crate) runtime: Runtime,
    pub(crate) env: Env,
    storage: Storage,
    tokens: Live<DesignTokens>,
    pub(crate) current: DesignTokens,
    retheme: Rc<Cell<bool>>,
    _theme_subscription: Subscription,
    pub(crate) text: Rc<dyn TextMeasure>,
    pub(crate) windows: Vec<AppWindow>,
    next_window: u64,
    active: Option<WindowId>,
    pub(crate) commands: Option<Commands>,
    on_tick: Option<Hook>,
    on_error: ErrorHandler,
    quit: bool,
    pub(crate) failure: Option<AppError>,
    started: Instant,
}

impl AppContext {
    pub(crate) fn new(
        platform: Platform,
        runtime: Runtime,
        env: Env,
        storage: Storage,
        tokens: Live<DesignTokens>,
        on_tick: Option<Hook>,
        on_error: ErrorHandler,
    ) -> Self {
        platform.attach(&runtime, &env, &tokens);
        let retheme = Rc::new(Cell::new(false));
        let watched = tokens.clone();
        let flag = retheme.clone();
        let theme_subscription = runtime.effect(move || {
            let _ = watched.get();
            flag.set(true);
        });
        Self {
            text: platform.text(),
            platform,
            current: Runtime::untracked(|| tokens.get()),
            runtime,
            env,
            storage,
            tokens,
            retheme,
            _theme_subscription: theme_subscription,
            windows: Vec::new(),
            next_window: 0,
            active: None,
            commands: None,
            on_tick,
            on_error,
            quit: false,
            failure: None,
            started: Instant::now(),
        }
    }

    pub fn runtime(&self) -> &Runtime {
        &self.runtime
    }

    pub fn services(&self) -> &Services {
        self.env.services()
    }

    pub fn storage(&self) -> &Storage {
        &self.storage
    }

    pub fn activate(&self) {
        self.platform.activate();
    }

    pub fn open(&mut self, scene: Scene) -> Result<WindowId, AppError> {
        let Scene {
            options,
            title,
            root,
            restore,
        } = scene;
        let mut native = self.platform.open_window(&options)?;
        if let Some(key) = &restore {
            self.place(&mut native, key, options.minimum());
        }
        let mut host = ViewHost::new(
            native.content_size(),
            self.current,
            self.env.clone(),
            self.runtime.clone(),
            self.text.clone(),
        );
        host.set_feedback(self.platform.feedback());
        host.set_key_convention(crate::capabilities().keyboard);
        host.mount(self.platform.frame(&mut native, root(), &self.runtime));
        native.show();
        let id = WindowId(self.next_window);
        self.next_window += 1;
        self.windows.push(AppWindow {
            id,
            native,
            host,
            title,
            restore,
        });
        self.active = Some(id);
        self.draw(id);
        Ok(id)
    }

    fn place(&self, native: &mut NativeWindow, key: &str, minimum: choscorui_core::Size) {
        let saved = self
            .storage()
            .with_settings(|settings| choscorui_core::WindowGeometry::restore(settings, key));
        if let Some(geometry) = saved {
            let frame = geometry.fit_to_screens(&self.platform.screens(), minimum);
            native.set_geometry(&choscorui_core::WindowGeometry { frame, ..geometry });
        }
    }

    pub fn close(&mut self, id: WindowId) {
        let Some(index) = self.index(id) else {
            return;
        };
        self.remember(index);
        let mut closed = self.windows.remove(index);
        closed.native.close();
        if self.active == Some(id) {
            self.active = self.windows.last().map(|entry| entry.id);
        }
    }

    fn remember(&self, index: usize) {
        let entry = &self.windows[index];
        let Some(key) = &entry.restore else {
            return;
        };
        let geometry = entry.native.geometry();
        if let Err(error) = self
            .storage()
            .update(|settings| geometry.store(settings, key))
        {
            let error = choscorui_compose::view::StorageError::Save {
                message: error.to_string(),
            };
            (self.on_error)(Some(entry.id), &ViewError::Storage(error));
        }
    }

    pub fn quit(&mut self) {
        self.quit = true;
    }

    pub fn active(&self) -> Option<WindowId> {
        self.active
    }

    pub fn windows(&self) -> Vec<WindowId> {
        self.windows.iter().map(|entry| entry.id).collect()
    }

    pub fn title(&self, id: WindowId) -> Option<String> {
        let index = self.index(id)?;
        Some(self.windows[index].native.title())
    }

    pub fn host(&mut self, id: WindowId) -> Option<&mut ViewHost> {
        let index = self.index(id)?;
        Some(&mut self.windows[index].host)
    }

    pub fn tokens(&self) -> DesignTokens {
        self.current
    }

    pub fn menu_bar(&self) -> Option<&MenuBarModel> {
        let commands = self.commands.as_ref()?;
        commands.native.as_ref()?;
        commands.current.as_ref().map(LoweredMenus::model)
    }

    pub fn choose(&mut self, command: MenuCommandId) -> bool {
        let chosen = self
            .commands
            .as_ref()
            .and_then(|commands| commands.native.as_ref())
            .is_some_and(|native| native.perform(command));
        self.run_commands();
        chosen
    }

    pub fn menu_panic_count(&self) -> usize {
        self.commands.as_ref().map_or(0, |commands| commands.panics)
    }

    pub fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }

    pub fn save(&mut self) {
        for index in 0..self.windows.len() {
            self.remember(index);
        }
        self.write_settings();
    }

    fn write_settings(&self) {
        if let Err(error) = self.storage.save() {
            self.storage.report(error);
        }
        for error in self.storage.take_errors() {
            (self.on_error)(None, &ViewError::Storage(error));
        }
    }

    pub(crate) fn index(&self, id: WindowId) -> Option<usize> {
        self.windows.iter().position(|entry| entry.id == id)
    }

    pub(crate) fn install_menu(&mut self) -> Result<(), AppError> {
        let Some(commands) = &mut self.commands else {
            return Ok(());
        };
        let Some(lowered) = commands.pending.borrow_mut().take() else {
            return Ok(());
        };
        let lowered = lowered.map_err(AppError::Menu)?;
        let native = self
            .platform
            .install_menu(lowered.model().clone())
            .map_err(AppError::Menu)?;
        commands.native = Some(native);
        commands.current = Some(lowered);
        Ok(())
    }

    fn run_commands(&mut self) {
        let Some(commands) = &mut self.commands else {
            return;
        };
        let (Some(native), Some(current)) = (&commands.native, &commands.current) else {
            return;
        };
        let actions: Vec<_> = native
            .take_activations()
            .into_iter()
            .filter_map(|id| current.action(id))
            .collect();
        for action in actions {
            if catch_unwind(AssertUnwindSafe(|| action())).is_err() {
                commands.panics += 1;
            }
        }
    }

    pub fn pump(&mut self) -> bool {
        let wait = self.wait();
        if let Err(error) = self.platform.wait(wait) {
            self.failure = Some(error);
        }
        self.run_commands();
        for id in self.windows() {
            self.deliver(id);
        }
        self.run_commands();
        self.env.services().poll();
        if let Some(tick) = self.on_tick.clone() {
            tick(self);
        }
        if let Err(error) = self.install_menu() {
            eprintln!("choscorui: {error}");
        }
        if self.retheme.replace(false) {
            let tokens = Runtime::untracked(|| self.tokens.get());
            if tokens != self.current {
                self.current = tokens;
                for entry in &mut self.windows {
                    entry.host.set_tokens(tokens);
                }
            }
        }
        for id in self.windows() {
            self.draw(id);
        }
        let running = !self.quit && !self.windows.is_empty() && self.failure.is_none();
        if running {
            self.write_settings();
        } else {
            self.save();
        }
        running
    }

    pub fn error(&self) -> Option<&AppError> {
        self.failure.as_ref()
    }

    fn wait(&self) -> Duration {
        let now = self.started.elapsed().as_secs_f64();
        let mut wait = IDLE_WAIT;
        for entry in &self.windows {
            if entry.host.needs_frame() {
                wait = wait.min(FRAME_WAIT);
            }
            if let Some(deadline) = entry.host.next_deadline() {
                wait = wait.min(Duration::from_secs_f64((deadline - now).max(0.0)));
            }
        }
        wait
    }

    fn deliver(&mut self, id: WindowId) {
        let Some(index) = self.index(id) else {
            return;
        };
        let entry = &mut self.windows[index];
        let (closing, focus) = entry.native.deliver(&mut entry.host);
        if focus == Some(true) {
            self.active = Some(id);
        }
        if closing {
            self.close(id);
        }
    }

    fn draw(&mut self, id: WindowId) {
        let Some(index) = self.index(id) else {
            return;
        };
        let now = self.started.elapsed().as_secs_f64();
        let entry = &mut self.windows[index];
        entry.host.advance(now);
        if let Some(title) = &entry.title {
            let title = title.get();
            if entry.native.title() != title {
                entry.native.set_title(&title);
            }
        }
        if entry.host.needs_frame() {
            entry.host.layout();
            entry.native.present(&mut entry.host);
            entry.native.set_cursor(entry.host.cursor());
            let (snapshot, changes) = entry.host.semantics();
            if let Err(error) = entry.native.publish(&snapshot, &changes) {
                eprintln!("choscorui: accessibility update failed: {error}");
            }
        }
        for (text, priority) in entry.host.take_announcements() {
            entry.native.announce(&text, priority);
        }
        for error in entry.host.take_errors() {
            (self.on_error)(Some(id), &error);
        }
    }
}
