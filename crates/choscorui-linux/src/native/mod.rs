mod clipboard;
mod keyboard;
mod paint;
mod pointer;
mod transfer;
mod types;
mod wayland;
mod window;
pub(crate) mod x11;

pub use choscorui_core::{
    ContextMenu, ImeEvent, MainMenu, Modifiers, PaintTiming, PostError, Poster, TextInputState,
    Timer, WindowEvent,
};
pub use clipboard::SystemClipboard;
pub(crate) use transfer::file_uri;
pub use types::{Error, Painter, ResizeEdge};
pub use window::Window;
pub(crate) use window::{Surface, WindowShared};

use crate::ffi::libc::{EventFd, TimerFd, Watch};
use crate::{BackendKind, BackendSelectionError, select_backend};
use choscorui_core::{
    BackendCapabilities, KeyConvention, MenuBarModel, MenuError, MenuRole, Screen, Size, Support,
    TaskQueue, Timers, WindowGeometry, WindowOptions,
};
use std::cell::{Cell, RefCell};
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

fn requested_backend() -> Option<BackendKind> {
    match std::env::var("CHOSCORUI_BACKEND").ok()?.as_str() {
        "wayland" => Some(BackendKind::Wayland),
        "x11" => Some(BackendKind::X11),
        _ => None,
    }
}

fn selection_error(error: BackendSelectionError) -> Error {
    Error::NoDisplay(match error {
        BackendSelectionError::NoDisplayServer => {
            "neither WAYLAND_DISPLAY nor DISPLAY is set".to_owned()
        }
        BackendSelectionError::RequestedUnavailable(BackendKind::Wayland) => {
            "CHOSCORUI_BACKEND=wayland, but WAYLAND_DISPLAY is not set".to_owned()
        }
        BackendSelectionError::RequestedUnavailable(BackendKind::X11) => {
            "CHOSCORUI_BACKEND=x11, but DISPLAY is not set".to_owned()
        }
    })
}

#[derive(Clone)]
enum Display {
    Wayland(Rc<wayland::Client>),
    X11(Rc<x11::Client>),
}

impl Display {
    fn connect() -> Result<Self, Error> {
        let requested = requested_backend();
        let wayland = std::env::var("WAYLAND_DISPLAY").ok();
        let x11 = std::env::var("DISPLAY").ok();
        let kind = select_backend(requested, wayland.as_deref(), x11.as_deref())
            .map_err(selection_error)?;
        match kind {
            BackendKind::Wayland => match wayland::Client::connect() {
                Ok(client) => Ok(Self::Wayland(client)),
                Err(error)
                    if requested.is_none() && x11.as_deref().is_some_and(|x| !x.is_empty()) =>
                {
                    Self::connect_x11().map_err(|_| error)
                }
                Err(error) => Err(error),
            },
            BackendKind::X11 => Self::connect_x11(),
        }
    }

    fn connect_x11() -> Result<Self, Error> {
        x11::Client::connect().map(Self::X11)
    }

    fn screens(&self) -> Vec<Screen> {
        match self {
            Self::Wayland(client) => client.screens(),
            Self::X11(client) => client.screens(),
        }
    }

    fn kind(&self) -> BackendKind {
        match self {
            Self::Wayland(_) => BackendKind::Wayland,
            Self::X11(_) => BackendKind::X11,
        }
    }

    fn has_data_transfer(&self) -> bool {
        match self {
            Self::Wayland(client) => client.has_data_device(),
            Self::X11(_) => true,
        }
    }

    fn has_input_methods(&self) -> bool {
        match self {
            Self::Wayland(client) => client.has_text_input(),
            Self::X11(client) => client.has_input_method(),
        }
    }

    fn set_selection(&self, payload: transfer::Payload) -> Result<(), Error> {
        match self {
            Self::Wayland(client) => client.set_selection(payload),
            Self::X11(client) => client.set_selection(payload),
        }
    }

    fn selection_changes(&self) -> u64 {
        match self {
            Self::Wayland(client) => client.selection_changes(),
            Self::X11(client) => client.selection_changes(),
        }
    }

    fn selection_formats(&self) -> Vec<choscorui_core::DragFormat> {
        match self {
            Self::Wayland(client) => match client.selection() {
                wayland::Contents::Empty => Vec::new(),
                wayland::Contents::Local(payload) => payload.formats(),
                wayland::Contents::Remote(id, mimes) => {
                    transfer::formats(&mimes, &mut |mime| client.receive(id, mime))
                }
            },
            Self::X11(client) => match client.selection() {
                x11::Contents::Empty => Vec::new(),
                x11::Contents::Local(payload) => payload.formats(),
                x11::Contents::Remote(mimes) => {
                    transfer::formats(&mimes, &mut |mime| client.receive(mime))
                }
            },
        }
    }

    fn read_selection(
        &self,
        formats: &[choscorui_core::DragFormat],
    ) -> Vec<choscorui_core::DragItem> {
        match self {
            Self::Wayland(client) => match client.selection() {
                wayland::Contents::Empty => Vec::new(),
                wayland::Contents::Local(payload) => payload.read(formats),
                wayland::Contents::Remote(id, mimes) => {
                    transfer::read(formats, &mimes, &mut |mime| client.receive(id, mime))
                }
            },
            Self::X11(client) => match client.selection() {
                x11::Contents::Empty => Vec::new(),
                x11::Contents::Local(payload) => payload.read(formats),
                x11::Contents::Remote(mimes) => {
                    transfer::read(formats, &mimes, &mut |mime| client.receive(mime))
                }
            },
        }
    }

    fn painter(&self) -> Painter {
        let gles = match self {
            Self::Wayland(client) => client.gles().is_some(),
            Self::X11(client) => client.gles().is_some(),
        };
        if gles { Painter::Gles } else { Painter::Cairo }
    }
}

struct OpenWindow {
    shared: std::rc::Weak<WindowShared>,
    surface: std::rc::Weak<dyn Surface>,
}

pub struct Application {
    display: Display,
    posted: TaskQueue,
    wake: Arc<EventFd>,
    timers: Timers,
    timer_fd: TimerFd,
    windows: RefCell<Vec<OpenWindow>>,
    app_id: RefCell<String>,
    stopped: Cell<bool>,
    buses: RefCell<Vec<crate::dbus::Connection>>,
    item_buses: RefCell<Vec<crate::dbus::Connection>>,
    _ui_thread: PhantomData<Rc<()>>,
}

impl Application {
    pub fn new() -> Result<Self, Error> {
        let display = Display::connect()?;
        let io = |error: std::io::Error| Error::Connection(error.to_string());
        let wake = Arc::new(EventFd::new().map_err(io)?);
        let signal = Arc::clone(&wake);
        Ok(Self {
            display,
            posted: TaskQueue::new(move || {
                let _ = signal.signal();
            }),
            wake,
            timers: Timers::default(),
            timer_fd: TimerFd::new().map_err(io)?,
            windows: RefCell::new(Vec::new()),
            app_id: RefCell::new(String::new()),
            stopped: Cell::new(false),
            buses: RefCell::new(Vec::new()),
            item_buses: RefCell::default(),
            _ui_thread: PhantomData,
        })
    }

    pub fn backend(&self) -> BackendKind {
        self.display.kind()
    }

    pub fn set_app_id(&self, id: &str) {
        *self.app_id.borrow_mut() = id.to_owned();
    }

    pub fn create_window(&self, options: WindowOptions) -> Result<Window, Error> {
        if !options.is_valid() {
            return Err(Error::InvalidSize);
        }
        if options.title().contains('\0') {
            return Err(Error::InvalidTitle);
        }
        let shared = WindowShared::new(
            options.title(),
            Size::new(options.width(), options.height()),
            options.style().clone(),
            self.display.painter(),
        );
        let surface: Rc<dyn window::Surface> = match &self.display {
            Display::Wayland(client) => {
                client.create_window(Rc::clone(&shared), &self.app_id.borrow())?
            }
            Display::X11(client) => {
                client.create_window(Rc::clone(&shared), &self.app_id.borrow())?
            }
        };
        let mut windows = self.windows.borrow_mut();
        windows.retain(|window| {
            let shared = window.shared.upgrade();
            shared.is_some_and(|shared| !shared.closed.get())
        });
        windows.push(OpenWindow {
            shared: Rc::downgrade(&shared),
            surface: Rc::downgrade(&surface),
        });
        Ok(Window { shared, surface })
    }

    pub fn install_main_menu(&self, model: MenuBarModel) -> Result<MainMenu, MenuError> {
        Ok(MainMenu::new(model))
    }

    pub fn window_count(&self) -> usize {
        match &self.display {
            Display::Wayland(client) => client.window_count(),
            Display::X11(client) => client.window_count(),
        }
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

    pub fn beep(&self) {
        let rung = match &self.display {
            Display::Wayland(client) => client.ring_bell(),
            Display::X11(client) => client.ring_bell(),
        };
        if !rung {
            crate::ffi::canberra::play_bell();
        }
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

    pub fn focused_window_handle(&self) -> Option<String> {
        self.open_windows()
            .iter()
            .find(|window| window.focused.get())
            .and_then(|window| window.parent_handle.borrow().clone())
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
                window.surface.set_parent(parent, true);
                window.shared.has_parent.set(true);
            }
        }
        ModalSession::block(&others)
    }

    pub fn block_windows(&self) -> ModalSession {
        ModalSession::block(&self.open_windows())
    }

    fn open_windows(&self) -> Vec<Rc<WindowShared>> {
        self.windows
            .borrow()
            .iter()
            .filter_map(|window| window.shared.upgrade())
            .filter(|window| !window.closed.get())
            .collect()
    }

    pub fn perform_role(&self, role: MenuRole) -> bool {
        let focused = self.windows.borrow().iter().find_map(|window| {
            let shared = window.shared.upgrade()?;
            (shared.focused.get() && !shared.closed.get())
                .then(|| window.surface.upgrade())
                .flatten()
        });
        let Some(surface) = focused else {
            return false;
        };
        let geometry = surface.geometry();
        match role {
            MenuRole::Minimize => surface.minimize(),
            MenuRole::Zoom => surface.set_maximized(!geometry.zoomed),
            MenuRole::FullScreen => surface.set_geometry(&WindowGeometry {
                full_screen: !geometry.full_screen,
                ..geometry
            }),
            _ => return false,
        }
        true
    }

    pub fn attach_bus(&self, connection: crate::dbus::Connection) {
        self.buses.borrow_mut().push(connection);
    }

    pub fn set_item_buses(&self, connections: Vec<crate::dbus::Connection>) {
        self.item_buses.replace(connections);
    }

    pub fn dispatch_next_event(&self, timeout: Duration) -> Result<bool, Error> {
        let now = Instant::now();
        let due = self
            .timers
            .next_deadline()
            .map(|deadline| deadline.saturating_duration_since(now));
        let _ = self.timer_fd.arm(due);
        let mut timeout = due.map_or(timeout, |due| timeout.min(due));
        let mut buses = self.buses.borrow().clone();
        buses.extend(self.item_buses.borrow().iter().cloned());
        let bus_watches: Vec<Vec<crate::dbus::WatchFd>> =
            buses.iter().map(crate::dbus::Connection::watches).collect();
        for own in buses
            .iter()
            .filter_map(crate::dbus::Connection::next_timeout)
        {
            timeout = timeout.min(own);
        }
        let mut extra = vec![
            Watch {
                fd: std::os::fd::AsFd::as_fd(&*self.wake),
                read: true,
                write: false,
            },
            Watch {
                fd: std::os::fd::AsFd::as_fd(&self.timer_fd),
                read: true,
                write: false,
            },
        ];
        extra.extend(bus_watches.iter().flatten().map(|watch| Watch {
            fd: std::os::fd::AsFd::as_fd(watch),
            read: watch.read(),
            write: watch.write(),
        }));
        let ready = match &self.display {
            Display::Wayland(client) => client.wait(&extra, Some(timeout))?,
            Display::X11(client) => client.wait(&extra, Some(timeout))?,
        };
        drop(extra);
        let mut handled = ready.iter().any(|ready| ready.read);
        let mut seen = ready.iter().skip(2);
        let mut lost = Vec::new();
        for (index, (bus, watches)) in buses.iter().zip(&bus_watches).enumerate() {
            for (watch, ready) in watches.iter().zip(seen.by_ref()) {
                bus.handle(
                    watch,
                    crate::dbus::Readiness {
                        read: ready.read,
                        write: ready.write,
                        hangup: ready.hangup,
                    },
                );
            }
            if bus.dispatch().is_err() {
                lost.push(index);
            }
        }
        if !lost.is_empty() {
            let mut index = 0;
            self.buses.borrow_mut().retain(|_| {
                let keep = !lost.contains(&index);
                index += 1;
                keep
            });
        }
        self.wake.clear();
        handled |= self.posted.run();
        if self
            .timers
            .next_deadline()
            .is_some_and(|deadline| deadline <= Instant::now())
            || ready.get(1).is_some_and(|ready| ready.read)
        {
            self.timer_fd.clear();
            handled |= self.timers.run_due();
        }
        if self.posted.take_stop() {
            self.stopped.set(true);
        }
        match &self.display {
            Display::Wayland(client) => {
                client.paint();
                client.flush();
            }
            Display::X11(client) => {
                client.paint();
                client.flush();
            }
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

    pub fn clipboard(&self) -> SystemClipboard {
        SystemClipboard::general(self.display.clone())
    }

    pub fn screens(&self) -> Vec<Screen> {
        self.display.screens()
    }

    pub fn screen_source(&self) -> impl Fn() -> Vec<Screen> + 'static {
        let display = self.display.clone();
        move || display.screens()
    }
}

#[must_use = "the other windows take input again when the session drops"]
pub struct ModalSession {
    blocked: Vec<(std::rc::Weak<WindowShared>, bool)>,
}

impl ModalSession {
    fn block(windows: &[Rc<WindowShared>]) -> Self {
        let blocked = windows
            .iter()
            .map(|window| (Rc::downgrade(window), window.blocked.replace(true)))
            .collect();
        Self { blocked }
    }
}

impl Drop for ModalSession {
    fn drop(&mut self) {
        for (window, was_blocked) in &self.blocked {
            if let Some(window) = window.upgrade() {
                window.blocked.set(*was_blocked);
            }
        }
    }
}

impl Drop for Application {
    fn drop(&mut self) {
        self.timers.cancel_all();
    }
}

pub fn capabilities() -> BackendCapabilities {
    static PROBED: OnceLock<BackendCapabilities> = OnceLock::new();
    let mut capabilities = *PROBED.get_or_init(probe);
    if crate::gles::failed() {
        capabilities.gpu_painting = Support::Unsupported;
    }
    capabilities
}

fn probe() -> BackendCapabilities {
    let display = match Display::connect() {
        Ok(display) => display,
        Err(Error::MissingProtocol(_)) => return BackendCapabilities::none("wayland"),
        Err(_) => return BackendCapabilities::none("headless"),
    };
    let mut capabilities = BackendCapabilities::none(match display.kind() {
        BackendKind::Wayland => "wayland",
        BackendKind::X11 => "x11",
    });
    capabilities.multiple_windows = Support::Supported;
    capabilities.text_shaping = crate::text_shaping_support();
    capabilities.image_codecs = crate::image_codecs_support();
    capabilities.keyboard = KeyConvention::Pc;
    if display.has_input_methods() {
        capabilities.input_methods = Support::Supported;
    }
    capabilities.native_menus = Support::Supported;
    capabilities.context_menus = Support::Supported;
    if display.has_data_transfer() {
        capabilities.clipboard = Support::Supported;
        capabilities.drag_and_drop = Support::Supported;
    }
    capabilities.gpu_painting = match display.painter() {
        Painter::Gles => Support::Supported,
        Painter::Cairo => Support::Unsupported,
    };
    capabilities
}
