mod clipboard;
mod drag;
mod ime;
mod keyboard;
mod paint;
mod pointer;
mod pump;
mod status_items;
mod taskbar;
mod transfer;
mod types;
mod window;

pub use choscorui_core::{
    ContextMenu, ImeEvent, MainMenu, Modifiers, PaintTiming, PostError, Poster, TextInputState,
    Timer, WindowEvent,
};
pub use clipboard::SystemClipboard;
pub use status_items::StatusItems;
pub use types::{Error, Painter};
pub use window::Window;

use crate::ffi::window::{active_window, callback_panics};
use crate::ffi::{com, display, input};
use crate::imaging::image_codecs_support;
use crate::paint::Renderer;
use choscorui_core::{
    Attention, BackendCapabilities, DesktopEvent, KeyConvention, MenuBarModel, MenuError, MenuRole,
    Point, Rect, Screen, Size, Support, TaskQueue, Timers, WindowOptions,
};
use pump::Pump;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
pub(crate) use window::WindowShared;

pub(super) fn points(rect: crate::ffi::window::RECT, scale: f64) -> Rect {
    Rect::new(
        Point::new(f64::from(rect.left) / scale, f64::from(rect.top) / scale),
        Size::new(
            f64::from(rect.width()) / scale,
            f64::from(rect.height()) / scale,
        ),
    )
}

pub(super) fn scale_of(dpi: u32) -> f64 {
    f64::from(dpi) / 96.0
}

pub struct Application {
    pump: Rc<Pump>,
    posted: TaskQueue,
    timers: Timers,
    windows: RefCell<Vec<Weak<WindowShared>>>,
    stopped: Cell<bool>,
}

impl Application {
    pub fn new() -> Result<Self, Error> {
        static SCALES: OnceLock<()> = OnceLock::new();
        SCALES.get_or_init(display::use_monitor_scales);
        com::enter();
        let pump = Pump::new()?;
        let waker = pump.waker();
        Ok(Self {
            pump,
            posted: TaskQueue::new(move || waker.wake()),
            timers: Timers::default(),
            windows: RefCell::default(),
            stopped: Cell::new(false),
        })
    }

    pub fn set_app_id(&self, id: &str) {
        display::set_app_id(id);
    }

    pub fn create_window(&self, options: WindowOptions) -> Result<Window, Error> {
        let window = Window::create(&self.pump, &options)?;
        let mut windows = self.windows.borrow_mut();
        windows.retain(|window| window.strong_count() > 0);
        windows.push(Rc::downgrade(&window.shared));
        Ok(window)
    }

    pub fn install_main_menu(&self, model: MenuBarModel) -> Result<MainMenu, MenuError> {
        Ok(MainMenu::new(model))
    }

    fn open_windows(&self) -> Vec<Rc<WindowShared>> {
        self.windows
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .filter(|window| !window.closed.get())
            .collect()
    }

    pub fn window_count(&self) -> usize {
        self.open_windows().len()
    }

    pub fn poster(&self) -> Poster {
        self.posted.poster()
    }

    pub fn schedule_once(
        &self,
        delay: Duration,
        action: impl FnOnce() + 'static,
    ) -> Result<Timer, Error> {
        Ok(self.timers.once(delay, action))
    }

    pub fn schedule_repeating(
        &self,
        interval: Duration,
        action: impl FnMut() + 'static,
    ) -> Result<Timer, Error> {
        if interval.is_zero() {
            return Err(Error::InvalidInterval);
        }
        Ok(self.timers.repeating(interval, action))
    }

    pub fn posted_panic_count(&self) -> usize {
        self.posted.panics()
    }

    pub fn timer_panic_count(&self) -> usize {
        self.timers.panics()
    }

    pub fn callback_panic_count(&self) -> usize {
        callback_panics()
    }

    pub(crate) fn work_aside<T: Send>(&self, work: impl FnOnce() -> T + Send) -> Option<T> {
        const FRAME: Duration = Duration::from_millis(10);
        let window = active_window();
        if let Some(window) = window {
            window.set_enabled(false);
        }
        let result = std::thread::scope(|scope| {
            let worker = scope.spawn(work);
            while !worker.is_finished() {
                self.pump.run(FRAME);
            }
            worker.join().ok()
        });
        if let Some(window) = window {
            window.set_enabled(true);
            window.activate();
        }
        result
    }

    pub fn beep(&self) {
        input::beep();
    }

    pub fn clipboard(&self) -> SystemClipboard {
        SystemClipboard::new(self.pump.window())
    }

    pub fn status_items(
        &self,
        report: impl Fn(DesktopEvent) + 'static,
    ) -> Result<StatusItems, Error> {
        StatusItems::new(&self.pump, report)
    }

    pub fn set_progress(&self, fraction: Option<f64>) -> Result<(), Error> {
        let shown = self
            .pump
            .taskbar
            .set_progress(&self.taskbar_windows(), fraction);
        shown
            .then_some(())
            .ok_or(Error::Unsupported("taskbar progress"))
    }

    pub fn set_badge(&self, text: Option<&str>) -> Result<(), Error> {
        let shown = self.pump.taskbar.set_badge(&self.taskbar_windows(), text);
        shown
            .then_some(())
            .ok_or(Error::Unsupported("taskbar badges"))
    }

    pub fn request_attention(&self, attention: Attention) {
        taskbar::request_attention(&self.open_windows(), attention);
    }

    fn taskbar_windows(&self) -> Vec<Rc<WindowShared>> {
        let mut windows = self.open_windows();
        windows.retain(|window| window.visible.get() && !window.has_parent.get());
        windows
    }

    pub fn is_active(&self) -> bool {
        self.open_windows()
            .iter()
            .any(|window| window.focused.get())
    }

    pub fn has_visible_windows(&self) -> bool {
        self.open_windows()
            .iter()
            .any(|window| window.visible.get())
    }

    pub fn begin_modal(&self, window: &Window) -> ModalSession {
        let mut others = self.open_windows();
        others.retain(|other| !Rc::ptr_eq(other, &window.shared));
        if !window.shared.has_parent.get() {
            let parent = others
                .iter()
                .find(|other| other.focused.get())
                .or_else(|| others.iter().rev().find(|other| other.visible.get()));
            if let Some(parent) = parent {
                window.shared.set_parent(parent);
            }
        }
        ModalSession::block(&others)
    }

    pub fn perform_role(&self, role: MenuRole) -> bool {
        let focused = self
            .open_windows()
            .into_iter()
            .find(|window| window.focused.get());
        let Some(window) = focused else {
            return false;
        };
        match role {
            MenuRole::Minimize => window.minimize(),
            MenuRole::Zoom => window.set_maximized(!window.is_maximized()),
            MenuRole::FullScreen => window.set_full_screen(!window.is_full_screen()),
            _ => return false,
        }
        true
    }

    pub fn dispatch_next_event(&self, timeout: Duration) -> Result<bool, Error> {
        let timeout = self.timers.next_deadline().map_or(timeout, |deadline| {
            timeout.min(deadline.saturating_duration_since(Instant::now()))
        });
        let mut handled = self.pump.run(timeout);
        handled |= self.posted.run();
        handled |= self.timers.run_due();
        if self.posted.take_stop() {
            self.stopped.set(true);
        }
        for window in self.open_windows() {
            window.paint_with_popup();
        }
        Ok(handled)
    }

    pub fn run(&self) -> Result<(), Error> {
        self.stopped.set(false);
        while !self.stopped.get() {
            self.dispatch_next_event(Duration::from_secs(3600))?;
        }
        self.stopped.set(false);
        Ok(())
    }

    pub fn stop(&self) {
        self.stopped.set(true);
        self.posted.stop();
    }

    pub fn screens(&self) -> Vec<Screen> {
        screens()
    }
}

impl Drop for Application {
    fn drop(&mut self) {
        self.timers.cancel_all();
        for window in self.open_windows() {
            window.hwnd.get().cancel_mode();
        }
        self.pump.close();
    }
}

fn screens() -> Vec<Screen> {
    display::monitors()
        .into_iter()
        .map(|monitor| {
            let scale = scale_of(monitor.dpi);
            Screen {
                name: monitor.name,
                frame: points(monitor.frame, scale),
                usable: points(monitor.work, scale),
                scale,
                primary: monitor.primary,
            }
        })
        .collect()
}

#[must_use = "the other windows take input again when the session drops"]
pub struct ModalSession {
    blocked: Vec<(Weak<WindowShared>, bool)>,
}

impl ModalSession {
    fn block(windows: &[Rc<WindowShared>]) -> Self {
        let blocked = windows
            .iter()
            .map(|window| (Rc::downgrade(window), window.set_blocked(true)))
            .collect();
        Self { blocked }
    }
}

impl Drop for ModalSession {
    fn drop(&mut self) {
        for (window, was_blocked) in &self.blocked {
            if let Some(window) = window.upgrade() {
                window.set_blocked(*was_blocked);
            }
        }
    }
}

pub(crate) fn painter() -> Option<Painter> {
    let renderer = Renderer::current().ok()?;
    Some(if renderer.graphics.is_hardware() {
        Painter::Hardware
    } else {
        Painter::Software
    })
}

pub fn capabilities() -> BackendCapabilities {
    static PROBED: OnceLock<BackendCapabilities> = OnceLock::new();
    *PROBED.get_or_init(|| {
        let Some(painter) = painter() else {
            return BackendCapabilities::none("headless");
        };
        let mut capabilities = BackendCapabilities::none("windows");
        for supported in [
            &mut capabilities.multiple_windows,
            &mut capabilities.native_menus,
            &mut capabilities.context_menus,
            &mut capabilities.input_methods,
            &mut capabilities.clipboard,
            &mut capabilities.drag_and_drop,
        ] {
            *supported = Support::Supported;
        }
        capabilities.text_shaping = crate::text_shaping_support();
        capabilities.image_codecs = image_codecs_support();
        capabilities.keyboard = KeyConvention::Pc;
        if painter == Painter::Hardware {
            capabilities.gpu_painting = Support::Supported;
        }
        capabilities
    })
}
