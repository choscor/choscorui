mod file_dialog;
mod title_bar;

use super::desktop::menus::Menus;
use super::desktop::{Accessibility, Accessible, AddAccessible, modal};
pub(crate) use super::desktop::{NativeMenu, NativeWindow};
use crate::{AppError, Waker};
use choscorui_compose::Runtime;
use choscorui_compose::view::{AnyView, Env, Live, ViewHost};
use choscorui_controls::{EstimatedText, ShapedText, TextMeasure};
use choscorui_core::{
    AlertResponse, AlertSpec, AnnouncementPriority, BackendCapabilities, ColorScheme, DesignTokens,
    DragFormat, DragItem, Feedback, MenuBarModel, MenuError, MenuRole, SemanticEntry, Service,
    ServiceError, Services, Support, WindowOptions,
};
use choscorui_linux::atspi::{AccessibleWindow, Bridge};
use choscorui_linux::dbus::Connection;
use choscorui_linux::services::{DesktopClipboard, NativeServices, ServiceOptions};
use choscorui_linux::{Application, Error, LinuxTextShaper, SystemClipboard, Window};
use std::cell::Cell;
use std::rc::{Rc, Weak};
use std::sync::OnceLock;
use std::time::Duration;
use title_bar::DrawnTitleBar;

static SHAPER: LinuxTextShaper = LinuxTextShaper;

pub mod platform {
    pub use crate::backend::desktop::NativeAccess;
    pub use crate::backend::desktop::modal::{DrawnDialogs, ModalDriver, ModalTurn};
    pub use choscorui_core::{AlertButton, AlertResponse, AlertSpec, AlertStyle, DialogError};
    pub use choscorui_linux::*;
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

pub(super) fn set_title_bar_scheme(_window: &Window, _scheme: ColorScheme) {}

pub(crate) struct Platform {
    pub(super) application: Rc<Application>,
    services: Rc<NativeServices>,
    pub(super) modal: Rc<modal::Modal>,
    accessibility: Accessibility,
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
        let accessibility: Accessibility = accessibility.map(|bridge| {
            let add: Rc<AddAccessible> = Rc::new(move |window| Box::new(bridge.add_window(window)));
            add
        });
        let modal = Rc::new(modal::Modal::new(
            application.clone(),
            accessibility.clone(),
            Self::text_measure(),
        ));
        services.set_file_dialog_fallback(Some(file_dialog::fallback(&modal)));
        services.set_alert_presenter(Some(alert_presenter(&modal)));
        services.set_portal_session(Some(portal_session(&application)));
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
        Ok(NativeWindow::new(window, &self.accessibility))
    }

    pub(crate) fn frame(
        &self,
        native: &mut NativeWindow,
        content: AnyView,
        runtime: &Runtime,
    ) -> AnyView {
        native.compose(&self.menus, runtime, DrawnTitleBar::for_window, content)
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

impl Accessible for AccessibleWindow {
    fn set_active(&self, active: bool) {
        self.set_active(active);
    }

    fn perform_actions(&self, host: &mut ViewHost) {
        for request in self.take_actions() {
            match request.part {
                Some(part) => host.perform_part(request.node, part, request.action),
                None => host.perform(request.node, request.action, request.value.as_deref()),
            };
        }
    }

    fn announce(&self, text: &str, priority: AnnouncementPriority) {
        self.announce(text, priority);
    }

    fn publish(&self, snapshot: &[SemanticEntry]) {
        self.publish(snapshot);
    }
}

fn alert_presenter(modal: &Rc<modal::Modal>) -> choscorui_linux::services::AlertPresenter {
    let modal = Rc::downgrade(modal);
    Box::new(move |request| {
        let failed = ServiceError::Failed(choscorui_core::Service::Alerts);
        let modal = modal.upgrade().ok_or(failed.clone())?;
        let spec = AlertSpec::try_from(request).map_err(|_| ServiceError::InvalidText)?;
        match modal.alert(&spec, None) {
            Ok(AlertResponse::Button(index)) => Ok(index),
            _ => Err(failed),
        }
    })
}

fn portal_session(
    application: &Rc<Application>,
) -> choscorui_linux::services::PortalSessionFactory {
    let application = Rc::clone(application);
    Box::new(move || {
        let application = Rc::clone(&application);
        let blocked = application.block_windows();
        Box::new(move || {
            let _ = &blocked;
            application
                .dispatch_next_event(modal::IDLE_WAIT)
                .map(drop)
                .map_err(|error| choscorui_linux::dbus::Error::Io(error.to_string()))
        })
    })
}
