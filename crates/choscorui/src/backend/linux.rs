mod chrome;
mod context_menu;

use super::Delivery;
use crate::{AppContext, AppError, Waker, WindowId};
use choscorui_compose::Runtime;
use choscorui_compose::view::{AnyView, DragRequest, Env, Live, ViewHost};
use choscorui_controls::{EstimatedText, ShapedText, ShortcutModifiers, TextMeasure};
use choscorui_core::{
    AnnouncementPriority, BackendCapabilities, ColorScheme, CompositionEvent, CursorShape,
    DesignTokens, DisplayList, DragFormat, DragItem, DragOperation, DragOperations, Feedback,
    MenuBarModel, MenuCommandId, MenuError, MenuRole, NativeFrame, Point, PointerEvent,
    SemanticChange, SemanticEntry, Service, ServiceError, Services, Size, Support, WindowCommand,
    WindowGeometry, WindowOptions, WindowState,
};
use choscorui_linux::atspi::{AccessibleWindow, Bridge};
use choscorui_linux::dbus::Connection;
use choscorui_linux::services::{DesktopClipboard, NativeServices, ServiceOptions};
use choscorui_linux::{
    Application, ContextMenu, Error, ImeEvent, LinuxTextShaper, MainMenu, Modifiers,
    SystemClipboard, TextInputState, Window, WindowEvent,
};
use chrome::{Chrome, Menus};
use std::cell::Cell;
use std::rc::{Rc, Weak};
use std::sync::OnceLock;
use std::time::Duration;

mod modal;
mod standard;

static SHAPER: LinuxTextShaper = LinuxTextShaper;

pub mod platform {
    pub use super::NativeAccess;
    pub use super::modal::{DrawnDialogs, ModalDriver, ModalTurn};
    pub use choscorui_core::{AlertButton, AlertResponse, AlertSpec, AlertStyle, DialogError};
    pub use choscorui_linux::*;
}

pub trait NativeAccess {
    fn native_application(&self) -> &Application;
    fn native_window(&mut self, id: WindowId) -> Option<&mut Window>;
    fn native_menu(&self) -> Option<&MainMenu>;
    fn show_context_menu(
        &mut self,
        id: WindowId,
        menu: &ContextMenu,
        at: Point,
    ) -> Option<MenuCommandId>;
}

impl NativeAccess for AppContext {
    fn native_application(&self) -> &Application {
        &self.platform.application
    }

    fn native_window(&mut self, id: WindowId) -> Option<&mut Window> {
        self.windows
            .iter_mut()
            .find(|entry| entry.id == id)
            .map(|entry| &mut entry.native.window)
    }

    fn native_menu(&self) -> Option<&MainMenu> {
        let commands = self.commands.as_ref()?;
        commands.native.as_ref().map(|native| &native.menu)
    }

    fn show_context_menu(
        &mut self,
        id: WindowId,
        menu: &ContextMenu,
        at: Point,
    ) -> Option<MenuCommandId> {
        context_menu::show(self, id, menu, at)
    }
}

pub(crate) fn capabilities() -> BackendCapabilities {
    static SERVICES: OnceLock<BackendCapabilities> = OnceLock::new();
    let mut capabilities = choscorui_linux::capabilities();
    if !capabilities.multiple_windows.is_supported() {
        return capabilities;
    }
    let services = *SERVICES.get_or_init(|| {
        let probe = NativeServices::new(ServiceOptions::new(""));
        probe.set_base_capabilities(BackendCapabilities::none("linux"));
        choscorui_core::ServiceBackend::capabilities(&probe)
    });
    capabilities.notifications = services.notifications;
    capabilities.status_items = services.status_items;
    capabilities.open_urls = services.open_urls;
    capabilities.system_appearance = services.system_appearance;
    capabilities.power = services.power;
    capabilities.spelling = services.spelling;
    capabilities.printing = services.printing;
    capabilities.trash = services.trash;
    capabilities.font_files = services.font_files;
    capabilities.recent_files = services.recent_files;
    capabilities.native_dialogs = Support::Supported;
    capabilities.alerts = Support::Supported;
    capabilities.accessibility = choscorui_linux::atspi::accessibility_support();
    capabilities
}

pub(crate) fn window_support() -> Support {
    capabilities().multiple_windows
}

fn app_error(error: Error) -> AppError {
    match error {
        Error::WrongThread => AppError::WrongThread,
        Error::InvalidSize | Error::InvalidTitle => AppError::InvalidWindowOptions,
        Error::NoDisplay(_) | Error::MissingProtocol(_) | Error::Library(_) => {
            AppError::Unsupported
        }
        _ => AppError::Unavailable,
    }
}

pub(crate) struct Platform {
    application: Rc<Application>,
    services: Rc<NativeServices>,
    modal: Rc<modal::Modal>,
    accessibility: Option<Rc<Bridge>>,
    menus: Menus,
    lost: Cell<bool>,
}

struct Selection(SystemClipboard);

impl DesktopClipboard for Selection {
    fn read(&self, formats: &[DragFormat]) -> Result<Vec<DragItem>, ServiceError> {
        self.0
            .read(formats)
            .map_err(|_| ServiceError::Failed(Service::Clipboard))
    }

    fn write(&self, items: &[DragItem]) -> Result<(), ServiceError> {
        self.0.write(items).map_err(|error| match error {
            Error::InvalidClipboardText => ServiceError::InvalidText,
            _ => ServiceError::Failed(Service::Clipboard),
        })
    }

    fn changes(&self) -> u64 {
        self.0.changes()
    }
}

struct Bell(Weak<Application>);

impl Feedback for Bell {
    fn beep(&self) {
        if let Some(application) = self.0.upgrade() {
            application.beep();
        }
    }
}

impl Platform {
    pub(crate) fn new(id: Option<&str>) -> Result<Self, AppError> {
        let application = Rc::new(Application::new().map_err(app_error)?);
        if let Some(id) = id {
            application.set_app_id(id);
        }
        let mut services = NativeServices::new(ServiceOptions::new(id.unwrap_or_default()));
        services.set_base_capabilities(capabilities());
        if capabilities().clipboard.is_supported() {
            services.set_desktop_clipboard(Some(Box::new(Selection(application.clipboard()))));
        }
        services.open_launch_arguments(std::env::args_os().skip(1));
        services.update_desktop_font();
        services.set_screens(Some(Box::new(application.screen_source())));
        if let Some(bus) = services.connection() {
            application.attach_bus(bus.clone());
        }
        let accessibility = Bridge::connect(id.unwrap_or("ChoscorUI application")).ok();
        if let Some(bridge) = &accessibility {
            application.attach_bus(bridge.connection().clone());
        }
        if let Ok(system_bus) = Connection::system() {
            let _ = services.watch_sleep(&system_bus);
        }
        let modal = Rc::new(modal::Modal::new(
            application.clone(),
            accessibility.clone(),
            Self::text_measure(),
        ));
        services.set_file_dialog_fallback(Some(modal::file_dialog_fallback(&modal)));
        services.set_alert_presenter(Some(modal::alert_presenter(&modal)));
        services.set_portal_session(Some(modal::portal_session(&application)));
        Ok(Self {
            application,
            services: Rc::new(services),
            modal,
            accessibility,
            menus: Menus::default(),
            lost: Cell::new(false),
        })
    }

    pub(crate) fn attach(&self, runtime: &Runtime, env: &Env, tokens: &Live<DesignTokens>) {
        self.modal.attach(runtime, env, tokens);
        self.menus.attach(env.app());
    }

    pub(crate) fn text(&self) -> Rc<dyn TextMeasure> {
        Self::text_measure()
    }

    fn text_measure() -> Rc<dyn TextMeasure> {
        if choscorui_linux::text_shaping_support().is_supported() {
            Rc::new(ShapedText::new(&SHAPER))
        } else {
            Rc::new(EstimatedText)
        }
    }

    pub(crate) fn feedback(&self) -> Rc<dyn Feedback> {
        Rc::new(Bell(Rc::downgrade(&self.application)))
    }

    pub(crate) fn services(&self) -> Services {
        Services::new(self.services.clone())
    }

    pub(crate) fn open_window(&self, options: &WindowOptions) -> Result<NativeWindow, AppError> {
        let window = self
            .application
            .create_window(options.clone())
            .map_err(app_error)?;
        let accessible = self
            .accessibility
            .as_ref()
            .map(|bridge| bridge.add_window(&window));
        Ok(NativeWindow {
            window,
            accessible,
            chrome: None,
            waiting: Vec::new(),
            drop_formats: Vec::new(),
        })
    }

    pub(crate) fn frame(
        &self,
        native: &mut NativeWindow,
        content: AnyView,
        runtime: &Runtime,
    ) -> AnyView {
        let (chrome, view) = Chrome::compose(&native.window, &self.menus, runtime, content);
        native.chrome = Some(chrome);
        view
    }

    pub(crate) fn install_menu(&self, model: MenuBarModel) -> Result<NativeMenu, MenuError> {
        let menu = self.application.install_main_menu(model)?;
        self.menus.install(menu.clone());
        Ok(NativeMenu { menu })
    }

    pub(crate) fn wait(&self, timeout: Duration) -> Result<(), AppError> {
        if self.lost.get() {
            return Err(AppError::Disconnected);
        }
        self.application
            .set_item_buses(self.services.item_connections());
        if let Err(error) = self.application.dispatch_next_event(timeout) {
            eprintln!("choscorui: {error}");
            self.lost.set(true);
            return Err(AppError::Disconnected);
        }
        self.services.set_active(self.application.is_active());
        self.services.update_desktop_font();
        self.services
            .set_has_visible_windows(self.application.has_visible_windows());
        if let Some(handle) = self.application.focused_window_handle() {
            self.services.set_parent_window(handle);
        }
        Ok(())
    }

    pub(crate) fn waker(&self) -> Waker {
        let poster = self.application.poster();
        Waker::new(move || {
            let _ = poster.wake();
        })
    }

    pub(crate) fn activate(&self) {}

    pub(crate) fn perform_role(&self, role: MenuRole) {
        self.application.perform_role(role);
    }
}

fn shortcut_modifiers(modifiers: Modifiers) -> ShortcutModifiers {
    ShortcutModifiers {
        shift: modifiers.shift,
        control: modifiers.control,
        option: modifiers.option,
        command: modifiers.command,
    }
}

fn is_press(event: &WindowEvent) -> bool {
    matches!(
        event,
        WindowEvent::CloseRequested
            | WindowEvent::Pointer {
                event: PointerEvent::Down { .. },
                ..
            }
    )
}

fn waits_for_modal(event: &WindowEvent) -> bool {
    matches!(
        event,
        WindowEvent::CloseRequested
            | WindowEvent::Pointer { .. }
            | WindowEvent::Key { .. }
            | WindowEvent::Gesture { .. }
            | WindowEvent::Text { .. }
            | WindowEvent::Ime(_)
            | WindowEvent::Drag(_)
    )
}

fn composition(event: ImeEvent) -> CompositionEvent {
    match event {
        ImeEvent::SetMarkedText {
            text,
            selected_utf16,
            replacement_utf16,
        } => CompositionEvent::Mark {
            text,
            selected_utf16,
            replacement_utf16,
        },
        ImeEvent::CommitText {
            text,
            replacement_utf16,
        } => CompositionEvent::Commit {
            text,
            replacement_utf16,
        },
        ImeEvent::Unmark => CompositionEvent::Unmark,
    }
}

pub(crate) struct NativeWindow {
    window: Window,
    accessible: Option<AccessibleWindow>,
    chrome: Option<Chrome>,
    waiting: Vec<WindowEvent>,
    drop_formats: Vec<DragFormat>,
}

impl NativeWindow {
    pub(crate) fn content_size(&self) -> Size {
        self.window.content_size()
    }

    pub(crate) fn show(&mut self) {
        self.window.show();
    }

    pub(crate) fn deliver(&mut self, host: &mut ViewHost, blocked: bool) -> Delivery {
        let mut delivery = Delivery::default();
        let mut events = std::mem::take(&mut self.waiting);
        events.extend(self.window.take_events());
        for event in events {
            if blocked && waits_for_modal(&event) {
                delivery.blocked |= is_press(&event);
                continue;
            }
            match event {
                WindowEvent::CloseRequested => delivery.close_requested = true,
                WindowEvent::Closing => delivery.closed = true,
                WindowEvent::Focused(focused) => {
                    if !focused {
                        host.cancel_interaction();
                    }
                    if let Some(accessible) = &self.accessible {
                        accessible.set_active(focused);
                    }
                    if let Some(chrome) = &mut self.chrome {
                        chrome.set_active(focused);
                    }
                    delivery.focused = focused;
                }
                WindowEvent::Resized { size, .. } => host.resize(size),
                WindowEvent::Pointer {
                    event,
                    modifiers,
                    details,
                } => {
                    let framed = (self.chrome.as_mut())
                        .is_some_and(|chrome| chrome.pointer(&self.window, host, event));
                    if !framed {
                        host.pointer_with(event, shortcut_modifiers(modifiers), details);
                    }
                }
                WindowEvent::Key { event, modifiers } => {
                    let modifiers = shortcut_modifiers(modifiers);
                    let used = (self.chrome.as_ref())
                        .is_some_and(|chrome| chrome.key(host, event, modifiers));
                    if !used {
                        host.key(event, modifiers);
                    }
                }
                WindowEvent::Gesture { event, modifiers } => {
                    host.gesture(event, shortcut_modifiers(modifiers));
                }
                WindowEvent::Text { text } => {
                    host.text(&text);
                }
                WindowEvent::Ime(event) => {
                    host.composition(composition(event));
                }
                WindowEvent::Occluded(occluded) => host.set_window_visible(!occluded),
                WindowEvent::Drag(event) => {
                    host.drag(event);
                }
                WindowEvent::DragEnded(operation) => host.drag_ended(operation),
                WindowEvent::ScaleChanged { .. } => {}
            }
        }
        self.sync_drops(host);
        delivery.drag_failed = self.start_drag(host);
        let requests = self
            .accessible
            .as_ref()
            .map(AccessibleWindow::take_actions)
            .unwrap_or_default();
        for request in requests {
            match request.part {
                Some(part) => host.perform_part(request.node, part, request.action),
                None => host.perform(request.node, request.action, request.value.as_deref()),
            };
        }
        if let Some(chrome) = &self.chrome {
            delivery.close_requested |= chrome.sync(&self.window, host);
        }
        let input = host.text_input();
        let active = input.is_some();
        let input = input.unwrap_or_default();
        self.window.set_text_input_state(TextInputState {
            active,
            text: input.text,
            selected_utf16: input.selected_utf16,
            marked_utf16: input.marked_utf16,
            caret: input.caret,
            secure: input.secure,
            captures_keys: host.captures_keys(),
        });
        delivery
    }

    fn sync_drops(&mut self, host: &ViewHost) {
        let formats = host.drop_formats();
        if formats != self.drop_formats {
            let operations = if formats.is_empty() {
                DragOperations::NONE
            } else {
                DragOperations::ALL
            };
            let _ = self.window.accept_drops(&formats, operations);
            self.drop_formats = formats;
        }
        if !self.drop_formats.is_empty() {
            self.window.set_drop_regions(host.drop_regions());
        }
    }

    fn start_drag(&self, host: &mut ViewHost) -> Option<String> {
        let DragRequest { items, frame, .. } = host.take_drag_request()?;
        let preview = self.window.capture_region(frame).ok();
        let started = self
            .window
            .begin_drag(&items, DragOperations::ALL, preview.as_ref());
        let error = started.err()?;
        host.drag_ended(DragOperation::None);
        Some(error.to_string())
    }

    pub(crate) fn title(&self) -> String {
        self.window.title()
    }

    pub(crate) fn set_title(&self, title: &str) {
        let _ = self.window.set_title(title);
    }

    pub(crate) fn set_color_scheme(&self, _scheme: ColorScheme) {}

    pub(crate) fn paint(&self, host: &mut ViewHost) -> DisplayList {
        let mut list = DisplayList::new();
        if let Some(chrome) = &self.chrome {
            chrome.paint_frame(&self.window, host, &mut list);
        }
        host.paint_into(&mut list);
        list
    }

    pub(crate) fn present(&self, list: DisplayList) {
        self.window.set_display_list(list);
    }

    pub(crate) fn set_native_views(&self, _frames: &[NativeFrame]) {}

    pub(crate) fn set_cursor(&self, shape: CursorShape) {
        let shape = match &self.chrome {
            Some(chrome) => chrome.cursor(shape),
            None => shape,
        };
        let _ = self.window.set_cursor(shape);
    }

    pub(crate) fn announce(
        &self,
        text: &str,
        priority: AnnouncementPriority,
    ) -> Result<(), String> {
        if let Some(accessible) = &self.accessible {
            accessible.announce(text, priority);
        }
        Ok(())
    }

    pub(crate) fn publish(
        &self,
        snapshot: &[SemanticEntry],
        _changes: &[SemanticChange],
    ) -> Result<(), String> {
        if let Some(accessible) = &self.accessible {
            accessible.publish(snapshot);
        }
        Ok(())
    }

    pub(crate) fn geometry(&self) -> WindowGeometry {
        self.window.geometry()
    }

    pub(crate) fn set_geometry(&mut self, geometry: &WindowGeometry) {
        let _ = self.window.set_geometry(geometry);
    }

    pub(crate) fn state(&self) -> WindowState {
        self.window.state()
    }

    pub(crate) fn attach(&self, child: &Self) {
        self.window.attach(&child.window);
    }

    pub(crate) fn run(&mut self, command: &WindowCommand) -> Result<(), String> {
        self.window.run(command).map_err(|error| error.to_string())
    }

    pub(crate) fn close(&mut self) {
        self.accessible = None;
        self.window.close();
    }
}

pub(crate) struct NativeMenu {
    menu: MainMenu,
}

impl NativeMenu {
    pub(crate) fn take_activations(&self) -> Vec<MenuCommandId> {
        self.menu.take_activations()
    }

    pub(crate) fn perform(&self, command: MenuCommandId) -> bool {
        self.menu.perform_action(command).unwrap_or(false)
    }
}
