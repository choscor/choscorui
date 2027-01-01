use crate::backend::{NativeWindow, Platform};
use crate::diagnostics::{
    SLOW_FRAME, SLOW_UPDATE, Session, SlowWork, Stopwatch, desktop_record, milliseconds,
};
use crate::menus::Commands;
use crate::{AppError, CloseReply, Scene, WindowId};
use choscorui_compose::view::{
    AnyView, AppAction, Env, Live, Storage, ViewError, ViewHost, WindowAction, WindowActions,
};
use choscorui_compose::{Property, Runtime, Subscription};
use choscorui_controls::TextMeasure;
use choscorui_core::{
    ColorScheme, DesignTokens, DesktopEvent, DesktopListener, Log, LogLevel, LogRecord, Services,
    SystemAppearance,
};
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

const IDLE_WAIT: Duration = Duration::from_millis(250);
const FRAME_WAIT: Duration = Duration::from_millis(16);

pub(crate) type Root = Rc<dyn Fn() -> AnyView>;
pub(crate) type Hook = Rc<dyn Fn(&mut AppContext)>;
pub(crate) type ErrorHandler = Rc<dyn Fn(Option<WindowId>, &ViewError)>;

pub(crate) type CloseHandler = Rc<dyn Fn() -> CloseReply>;

pub(crate) struct Look {
    pub(crate) appearance: Property<SystemAppearance>,
    pub(crate) tokens: Live<DesignTokens>,
}

pub(crate) struct Hooks {
    pub(crate) on_tick: Option<Hook>,
    pub(crate) on_quit_request: Option<CloseHandler>,
    pub(crate) on_error: ErrorHandler,
}

pub(crate) struct AppWindow {
    pub(crate) id: WindowId,
    pub(crate) native: NativeWindow,
    host: ViewHost,
    title: Option<Live<String>>,
    restore: Option<String>,
    on_close_request: Option<CloseHandler>,
    actions: WindowActions,
    opened: Instant,
    frames: u64,
    slow: SlowWork,
}

impl AppWindow {
    fn finish_frame(&mut self, log: &Log, now: Duration, watch: &Stopwatch) {
        self.frames += 1;
        if log.enabled(LogLevel::Trace) {
            let mut record = LogRecord::new(LogLevel::Trace, "choscorui.frame", "frame drawn")
                .field("window", self.id.0)
                .field("frame", self.frames)
                .field(
                    "measured",
                    self.host.layout_engine().stats().leaf_measurements,
                );
            for (name, part) in watch.parts() {
                record = record.field(format!("{name}_ms"), milliseconds(*part));
            }
            log.write(&record);
        }
        if self.frames > 1
            && let Some(record) = self.slow.observe(now, watch.parts())
        {
            log.write(&record.field("window", self.id.0));
        }
    }
}

pub struct AppContext {
    pub(crate) platform: Platform,
    pub(crate) runtime: Runtime,
    pub(crate) env: Env,
    storage: Storage,
    appearance: Property<SystemAppearance>,
    tokens: Live<DesignTokens>,
    pub(crate) current: DesignTokens,
    retheme: Rc<Cell<bool>>,
    _theme_subscription: Subscription,
    pub(crate) text: Rc<dyn TextMeasure>,
    pub(crate) windows: Vec<AppWindow>,
    next_window: u64,
    active: Option<WindowId>,
    pub(crate) commands: Option<Commands>,
    hooks: Hooks,
    quit: bool,
    pub(crate) failure: Option<AppError>,
    slow: SlowWork,
    _desktop: DesktopListener,
    pub(crate) session: Session,
}

impl AppContext {
    pub(crate) fn new(
        session: Session,
        platform: Platform,
        runtime: Runtime,
        env: Env,
        storage: Storage,
        Look { appearance, tokens }: Look,
        hooks: Hooks,
    ) -> Self {
        platform.attach(&runtime, &env, &tokens);
        let retheme = Rc::new(Cell::new(false));
        let watched = tokens.clone();
        let flag = retheme.clone();
        let theme_subscription = runtime.effect(move || {
            let _ = watched.get();
            flag.set(true);
        });
        let log = session.log().clone();
        let app = env.app().clone();
        let desktop: DesktopListener = Rc::new(move |event| {
            log.write(&desktop_record(event));
            if *event == DesktopEvent::QuitRequested {
                app.request_quit();
            }
        });
        env.services().listen(&desktop);
        Self {
            text: platform.text(),
            platform,
            current: Runtime::untracked(|| tokens.get()),
            runtime,
            env,
            storage,
            appearance,
            tokens,
            retheme,
            _theme_subscription: theme_subscription,
            windows: Vec::new(),
            next_window: 0,
            active: None,
            commands: None,
            hooks,
            quit: false,
            failure: None,
            slow: SlowWork::new("slow update", SLOW_UPDATE),
            _desktop: desktop,
            session,
        }
    }

    pub fn runtime(&self) -> &Runtime {
        &self.runtime
    }

    pub fn services(&self) -> &Services {
        self.env.services()
    }

    pub fn log(&self) -> &Log {
        self.session.log()
    }

    pub fn storage(&self) -> &Storage {
        &self.storage
    }

    pub fn activate(&self) {
        self.platform.activate();
    }

    pub fn open(&mut self, scene: Scene) -> Result<WindowId, AppError> {
        let opened = Instant::now();
        let Scene {
            options,
            title,
            root,
            restore,
            on_close_request,
        } = scene;
        let mut native = self.platform.open_window(&options)?;
        if let Some(key) = &restore {
            self.place(&mut native, key, options.minimum());
        }
        let actions = WindowActions::new();
        let mut env = self.env.clone();
        env.set_window(actions.clone());
        let mut host = ViewHost::new(
            native.content_size(),
            self.current,
            env,
            self.runtime.clone(),
            self.text.clone(),
        );
        host.set_feedback(self.platform.feedback());
        host.set_key_convention(crate::capabilities().keyboard);
        host.set_accessibility(self.appearance.get_untracked().accessibility);
        native.set_color_scheme(self.current.scheme);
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
            on_close_request,
            actions,
            opened,
            frames: 0,
            slow: SlowWork::new("slow frame", SLOW_FRAME),
        });
        self.active = Some(id);
        self.draw(id);
        self.log().write(
            &LogRecord::new(LogLevel::Info, "choscorui.window", "window opened")
                .field("window", id.0)
                .field("first_frame_ms", milliseconds(opened.elapsed())),
        );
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
        self.log().write(
            &LogRecord::new(LogLevel::Info, "choscorui.window", "window closed")
                .field("window", id.0)
                .field("seconds", closed.opened.elapsed().as_secs_f64())
                .field("frames", closed.frames),
        );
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
            self.report(Some(entry.id), &ViewError::Storage(error));
        }
    }

    pub fn request_close(&mut self, id: WindowId) -> bool {
        let Some(index) = self.index(id) else {
            return false;
        };
        let reply = self.windows[index]
            .on_close_request
            .as_ref()
            .map_or(CloseReply::Close, |ask| ask());
        self.log().write(
            &LogRecord::new(LogLevel::Info, "choscorui.window", "asked to close")
                .field("window", id.0)
                .field("allowed", reply == CloseReply::Close),
        );
        if reply == CloseReply::Close {
            self.close(id);
        }
        reply == CloseReply::Close
    }

    pub fn request_quit(&mut self) -> bool {
        let app = self.hooks.on_quit_request.iter();
        let windows = self
            .windows
            .iter()
            .filter_map(|entry| entry.on_close_request.as_ref());
        let allowed = app.chain(windows).all(|ask| ask() == CloseReply::Close);
        self.log().write(
            &LogRecord::new(LogLevel::Info, "choscorui.app", "asked to quit")
                .field("allowed", allowed),
        );
        self.quit |= allowed;
        allowed
    }

    fn run_actions(&mut self) {
        for id in self.windows() {
            let Some(index) = self.index(id) else {
                continue;
            };
            for action in self.windows[index].actions.take() {
                match action {
                    WindowAction::Close => self.close(id),
                    WindowAction::RequestClose => {
                        self.request_close(id);
                    }
                }
                if self.index(id).is_none() {
                    break;
                }
            }
        }
        for action in self.env.app().clone().take() {
            match action {
                AppAction::Quit => self.quit(),
                AppAction::RequestQuit => {
                    self.request_quit();
                }
                AppAction::Perform(role) => self.perform_role(role),
            }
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

    pub fn elapsed(&self) -> Duration {
        self.session.elapsed()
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
            self.report(None, &ViewError::Storage(error));
        }
    }

    fn report(&self, window: Option<WindowId>, error: &ViewError) {
        let level = match error {
            ViewError::Clamped(_) => LogLevel::Warn,
            _ => LogLevel::Error,
        };
        let mut record = LogRecord::new(level, "choscorui.view", error.to_string());
        if let Some(WindowId(window)) = window {
            record = record.field("window", window);
        }
        self.log().write(&record);
        (self.hooks.on_error)(window, error);
    }

    pub(crate) fn index(&self, id: WindowId) -> Option<usize> {
        self.windows.iter().position(|entry| entry.id == id)
    }

    pub fn pump(&mut self) -> bool {
        let wait = self.wait();
        if let Err(error) = self.platform.wait(wait) {
            self.failure = Some(error);
        }
        let mut watch = Stopwatch::start(self.services().dialog_time());
        self.run_commands();
        watch.lap_without("commands", self.services().dialog_time());
        for id in self.windows() {
            self.deliver(id);
        }
        self.run_commands();
        watch.lap_without("input", self.services().dialog_time());
        self.env.services().poll();
        watch.lap_without("services", self.services().dialog_time());
        if let Some(tick) = self.hooks.on_tick.clone() {
            tick(self);
        }
        self.run_actions();
        watch.lap_without("tick", self.services().dialog_time());
        if let Some(record) = self.slow.observe(self.session.elapsed(), watch.parts()) {
            self.log().write(&record);
        }
        if let Err(error) = self.install_menu() {
            self.log().error("choscorui.menu", &error.to_string());
        }
        self.follow_system();
        if self.retheme.replace(false) {
            let tokens = Runtime::untracked(|| self.tokens.get());
            if tokens != self.current {
                self.current = tokens;
                for entry in &mut self.windows {
                    entry.host.set_tokens(tokens);
                    entry.native.set_color_scheme(tokens.scheme);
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

    fn follow_system(&mut self) {
        let Ok(appearance) = self.services().system_appearance() else {
            return;
        };
        let before = self.appearance.get_untracked();
        if appearance == before {
            return;
        }
        self.log().write(
            &LogRecord::new(
                LogLevel::Info,
                "choscorui.app",
                "the system appearance changed",
            )
            .field("dark", appearance.scheme == ColorScheme::Dark)
            .field("high_contrast", appearance.accessibility.high_contrast)
            .field("reduced_motion", appearance.accessibility.reduced_motion),
        );
        if appearance.accessibility != before.accessibility {
            for entry in &mut self.windows {
                entry.host.set_accessibility(appearance.accessibility);
            }
        }
        self.appearance.set(appearance);
    }

    fn wait(&self) -> Duration {
        let now = self.session.elapsed().as_secs_f64();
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
        let delivery = entry.native.deliver(&mut entry.host);
        if delivery.focused {
            self.active = Some(id);
        }
        if delivery.closed {
            self.close(id);
        } else if delivery.close_requested {
            self.request_close(id);
        }
    }

    fn draw(&mut self, id: WindowId) {
        let Some(index) = self.index(id) else {
            return;
        };
        let now = self.session.elapsed();
        let log = self.session.log().clone();
        let entry = &mut self.windows[index];
        let mut watch = Stopwatch::start(Duration::ZERO);
        entry.host.advance(now.as_secs_f64());
        watch.lap("update");
        if let Some(title) = &entry.title {
            let title = title.get();
            if entry.native.title() != title {
                entry.native.set_title(&title);
            }
        }
        if entry.host.needs_frame() {
            entry.host.layout();
            watch.lap("layout");
            let list = entry.native.paint(&mut entry.host);
            watch.lap("paint");
            entry.native.present(list);
            entry.native.set_cursor(entry.host.cursor());
            watch.lap("present");
            let (snapshot, changes) = entry.host.semantics();
            if let Err(error) = entry.native.publish(&snapshot, &changes) {
                log.write(
                    &LogRecord::new(
                        LogLevel::Error,
                        "choscorui.accessibility",
                        "an update failed",
                    )
                    .field("window", id.0)
                    .field("error", error),
                );
            }
            watch.lap("semantics");
            entry.finish_frame(&log, now, &watch);
        }
        for (text, priority) in entry.host.take_announcements() {
            if let Err(error) = entry.native.announce(&text, priority) {
                log.write(
                    &LogRecord::new(
                        LogLevel::Error,
                        "choscorui.accessibility",
                        "an announcement failed",
                    )
                    .field("window", id.0)
                    .field("error", error),
                );
            }
        }
        for error in entry.host.take_errors() {
            self.report(Some(id), &error);
        }
    }
}
