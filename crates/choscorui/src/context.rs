use crate::backend::{NativeWindow, Platform};
use crate::diagnostics::{SLOW_UPDATE, Session, SlowWork, Stopwatch, desktop_record, milliseconds};
use crate::documents::DocumentApp;
use crate::menus::Commands;
use crate::scene::{Openings, Parent};
use crate::{AppError, CloseReply, Scene, WindowId};
use choscorui_compose::view::{AnyView, Env, Live, Storage, ViewError, ViewHost, WindowActions};
use choscorui_compose::{Property, Runtime, Subscription};
use choscorui_controls::{ControlKind, Recipe, TextMeasure};
use choscorui_core::{
    ColorScheme, CrashReport, DesignTokens, DesktopEvent, DesktopListener, Log, LogLevel,
    LogRecord, Services, SystemAppearance, WindowState,
};
use std::cell::{Cell, RefCell};
use std::process::Command;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

const IDLE_WAIT: Duration = Duration::from_millis(250);
const FRAME_WAIT: Duration = Duration::from_millis(16);

pub(crate) type Root = Rc<dyn Fn() -> AnyView>;
pub(crate) type Hook = Rc<dyn Fn(&mut AppContext)>;
pub(crate) type ErrorHandler = Rc<dyn Fn(Option<WindowId>, &ViewError)>;

pub(crate) type DesktopHook = Rc<dyn Fn(&mut AppContext, &DesktopEvent)>;
pub(crate) type CloseHandler = Rc<dyn Fn() -> CloseReply>;

pub(crate) struct Look {
    pub(crate) appearance: Property<SystemAppearance>,
    pub(crate) tokens: Live<DesignTokens>,
}

pub(crate) struct Hooks {
    pub(crate) on_tick: Option<Hook>,
    pub(crate) on_quit_request: Option<CloseHandler>,
    pub(crate) on_desktop_event: Option<DesktopHook>,
    pub(crate) on_error: ErrorHandler,
    pub(crate) reopen: Option<Scene>,
    pub(crate) documents: Option<Rc<dyn DocumentApp>>,
}

pub(crate) type Recipes = Vec<(ControlKind, Rc<dyn Recipe>)>;

#[derive(Clone)]
pub struct Waker(Arc<dyn Fn() + Send + Sync>);

impl Waker {
    pub(crate) fn new(wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self(Arc::new(wake))
    }

    pub fn wake(&self) {
        (self.0)();
    }
}

impl std::fmt::Debug for Waker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Waker")
    }
}

pub(crate) struct AppWindow {
    pub(crate) id: WindowId,
    pub(crate) native: NativeWindow,
    pub(crate) host: ViewHost,
    pub(crate) title: Option<Live<String>>,
    pub(crate) restore: Option<String>,
    pub(crate) on_close_request: Option<CloseHandler>,
    pub(crate) actions: WindowActions,
    pub(crate) state: Property<WindowState>,
    pub(crate) scene: Option<String>,
    pub(crate) parent: Option<Parent>,
    pub(crate) opened: Instant,
    pub(crate) frames: u64,
    pub(crate) slow: SlowWork,
}

impl AppWindow {
    fn finish_frame(&mut self, log: &Log, now: Duration, watch: &Stopwatch) {
        self.frames += 1;
        self.host
            .record_frame(watch.parts().iter().map(|(_, part)| *part).sum());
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
    pub(crate) appearance: Property<SystemAppearance>,
    tokens: Live<DesignTokens>,
    pub(crate) current: DesignTokens,
    retheme: Rc<Cell<bool>>,
    _theme_subscription: Subscription,
    pub(crate) text: Rc<dyn TextMeasure>,
    pub(crate) windows: Vec<AppWindow>,
    pub(crate) next_window: u64,
    pub(crate) active: Option<WindowId>,
    pub(crate) openings: Openings,
    pub(crate) stay_open: bool,
    pub(crate) developer_tools: bool,
    pub(crate) commands: Option<Commands>,
    pub(crate) hooks: Hooks,
    pub(crate) quit: bool,
    relaunch: bool,
    failure: Option<AppError>,
    pub(crate) recipes: Recipes,
    slow: SlowWork,
    events: Rc<RefCell<Vec<DesktopEvent>>>,
    _desktop: DesktopListener,
    pub(crate) session: Session,
}

fn start_again() -> std::io::Result<()> {
    Command::new(std::env::current_exe()?)
        .args(std::env::args_os().skip(1))
        .spawn()
        .map(drop)
}

impl AppContext {
    pub(crate) fn new(
        session: Session,
        platform: Platform,
        runtime: Runtime,
        mut env: Env,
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
        let events: Rc<RefCell<Vec<DesktopEvent>>> = Rc::default();
        let heard = events.clone();
        let openings = Openings::default();
        env.set_value(openings.clone());
        let desktop: DesktopListener = Rc::new(move |event| {
            log.write(&desktop_record(event));
            if *event == DesktopEvent::QuitRequested {
                app.request_quit();
            }
            heard.borrow_mut().push(event.clone());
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
            openings,
            stay_open: false,
            developer_tools: false,
            commands: None,
            hooks,
            recipes: Recipes::new(),
            quit: false,
            relaunch: false,
            failure: None,
            slow: SlowWork::new("slow update", SLOW_UPDATE),
            events,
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

    pub fn last_crash(&self) -> Option<CrashReport> {
        self.services().last_crash(self.log())
    }

    pub fn storage(&self) -> &Storage {
        &self.storage
    }

    pub fn waker(&self) -> Waker {
        self.platform.waker()
    }

    pub fn activate(&self) {
        self.platform.activate();
    }

    pub fn quit(&mut self) {
        self.quit = true;
    }

    pub fn relaunch(&mut self) {
        self.relaunch = true;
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

    pub(crate) fn report(&self, window: Option<WindowId>, error: &ViewError) {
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
        self.answer_desktop();
        watch.lap_without("services", self.services().dialog_time());
        if let Some(tick) = self.hooks.on_tick.clone() {
            tick(self);
        }
        if let Some(documents) = self.hooks.documents.clone() {
            documents.tick(self);
        }
        self.run_actions();
        self.track_windows();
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
        let running =
            !self.quit && (self.stay_open || !self.windows.is_empty()) && self.failure.is_none();
        if running {
            self.write_settings();
        } else {
            self.save();
        }
        running
    }

    pub fn finish(mut self) -> Result<(), AppError> {
        let (failure, relaunch) = (self.failure.take(), self.relaunch);
        drop(self);
        match failure {
            Some(error) => Err(error),
            None if relaunch => start_again().map_err(|_| AppError::Unavailable),
            None => Ok(()),
        }
    }

    fn answer_desktop(&mut self) {
        let events = self.events.take();
        for event in &events {
            if let Some(documents) = &self.hooks.documents {
                documents.desktop(event);
            }
            if let Some(handler) = self.hooks.on_desktop_event.clone() {
                handler(self, event);
            }
            if matches!(event, DesktopEvent::Reopen { .. }) {
                self.reopen();
            }
        }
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

    pub(crate) fn draw(&mut self, id: WindowId) {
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
            entry.native.set_native_views(&entry.host.native_frames());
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
