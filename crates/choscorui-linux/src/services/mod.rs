mod appearance;
mod application;
mod dbusmenu;
mod file_chooser;
mod introspect;
mod links;
mod mimeapps;
mod notifications;
mod portal;
mod power;
mod printing;
mod recent;
mod spelling;
mod status_item;
mod trash;
mod urls;

pub use appearance::SystemAppearance;
pub use application::launch_events;
pub use file_chooser::{FileChooserError, FileChooserRequest, FileDialogResponse, choose_files};
pub use mimeapps::XdgDirs;
pub use notifications::NotificationRoute;
pub use urls::{url_handler, url_handler_in};

use crate::dbus::{self, Connection};
use appearance::AppearanceWatch;
use application::ApplicationService;
use choscorui_core::{
    AccessibilityPreferences, AlertRequest, AppInfo, AppUsage, Awake, BackendCapabilities,
    ColorScheme, Condition, DesktopEvent, DragFormat, DragItem, FileDialogRequest, FontFamily,
    KeepAwake, NotificationPermission, PowerState, PrintJob, Screen, Service, ServiceBackend,
    ServiceError, StatusItemSpec, Support, SystemNotification,
};
use notifications::Notifier;
use power::SleepWatch;
use recent::RecentFiles;
use spelling::Speller;
use status_item::StatusItem;
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::VecDeque;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DesktopError {
    InvalidUrl,
    NoHandler,
    InvalidText,
    Unavailable,
    Failed(String),
}

impl std::fmt::Display for DesktopError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidUrl => f.write_str("the URL is not valid"),
            Self::NoHandler => f.write_str("no application opens the URL"),
            Self::InvalidText => f.write_str("text contains an interior NUL character"),
            Self::Unavailable => f.write_str("the desktop service is not available"),
            Self::Failed(reason) => write!(f, "the desktop request failed: {reason}"),
        }
    }
}

impl std::error::Error for DesktopError {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ServiceOptions {
    pub app_id: String,
    pub flatpak: bool,
}

impl ServiceOptions {
    pub fn new(app_id: impl Into<String>) -> Self {
        Self {
            app_id: app_id.into(),
            flatpak: Path::new("/.flatpak-info").exists(),
        }
    }
}

pub type FileDialogFallback =
    Box<dyn Fn(&FileChooserRequest) -> Result<FileDialogResponse, ServiceError>>;

pub type PortalSession = Box<dyn Fn() -> Result<(), dbus::Error>>;

pub type PortalSessionFactory = Box<dyn Fn() -> PortalSession>;

pub type ScreenSource = Box<dyn Fn() -> Vec<Screen>>;

pub type AlertPresenter = Box<dyn Fn(&AlertRequest) -> Result<usize, ServiceError>>;

pub trait DesktopClipboard {
    fn read(&self, formats: &[DragFormat]) -> Result<Vec<DragItem>, ServiceError>;
    fn write(&self, items: &[DragItem]) -> Result<(), ServiceError>;
    fn changes(&self) -> u64;
}

type EventQueue = Rc<RefCell<VecDeque<DesktopEvent>>>;

pub struct NativeServices {
    connection: Option<Connection>,
    options: ServiceOptions,
    base: Cell<BackendCapabilities>,
    portal: bool,
    host: Cell<bool>,
    notifier: Option<Notifier>,
    status_items: RefCell<Vec<StatusItem>>,
    screens: RefCell<Option<ScreenSource>>,
    appearance: Option<AppearanceWatch>,
    desktop_font: RefCell<Option<Option<String>>>,
    application: Option<ApplicationService>,
    events: EventQueue,
    visible_windows: Rc<Cell<bool>>,
    active: Cell<bool>,
    parent_window: RefCell<String>,
    file_dialog_fallback: RefCell<Option<FileDialogFallback>>,
    portal_session: RefCell<Option<PortalSessionFactory>>,
    alert_presenter: RefCell<Option<AlertPresenter>>,
    sleep: Option<SleepWatch>,
    speller: OnceCell<Option<Speller>>,
    clipboard: RefCell<Option<Box<dyn DesktopClipboard>>>,
}

impl std::fmt::Debug for NativeServices {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NativeServices")
            .field("app_id", &self.options.app_id)
            .field("bus", &self.connection.is_some())
            .finish_non_exhaustive()
    }
}

fn failed(service: Service) -> impl Fn(dbus::Error) -> ServiceError {
    move |error| match error {
        dbus::Error::InvalidArgument(_) => ServiceError::InvalidText,
        _ => ServiceError::Failed(service),
    }
}

fn open_error(error: DesktopError) -> ServiceError {
    match error {
        DesktopError::InvalidUrl => ServiceError::InvalidUrl,
        DesktopError::NoHandler => ServiceError::NoHandler,
        DesktopError::InvalidText => ServiceError::InvalidText,
        DesktopError::Unavailable | DesktopError::Failed(_) => {
            ServiceError::Failed(Service::OpenUrls)
        }
    }
}

impl NativeServices {
    pub fn new(options: ServiceOptions) -> Self {
        Self::with_connection(Connection::session().ok(), options)
    }

    pub fn with_connection(connection: Option<Connection>, options: ServiceOptions) -> Self {
        let events = EventQueue::default();
        let visible_windows = Rc::new(Cell::new(false));
        let mut services = Self {
            connection: None,
            base: Cell::new(BackendCapabilities::none("linux")),
            portal: false,
            host: Cell::new(false),
            notifier: None,
            status_items: RefCell::default(),
            screens: RefCell::default(),
            appearance: None,
            desktop_font: RefCell::default(),
            application: None,
            events: Rc::clone(&events),
            visible_windows: Rc::clone(&visible_windows),
            active: Cell::new(false),
            parent_window: RefCell::default(),
            file_dialog_fallback: RefCell::default(),
            portal_session: RefCell::default(),
            alert_presenter: RefCell::default(),
            sleep: None,
            speller: OnceCell::new(),
            clipboard: RefCell::default(),
            options,
        };
        let Some(connection) = connection else {
            return services;
        };
        services.portal = connection.name_available(portal::DESKTOP).unwrap_or(false);
        let route = if services.options.flatpak {
            NotificationRoute::Portal
        } else {
            NotificationRoute::Server
        };
        services.notifier = Notifier::new(&connection, route, &services.options.app_id)
            .ok()
            .flatten();
        services.host.set(status_item::host_available(&connection));
        services.appearance = AppearanceWatch::new(&connection).ok().flatten();
        services.application = ApplicationService::export(
            &connection,
            &services.options.app_id,
            events,
            visible_windows,
        )
        .ok();
        services.connection = Some(connection);
        services
    }

    pub fn connection(&self) -> Option<&Connection> {
        self.connection.as_ref()
    }

    pub fn options(&self) -> &ServiceOptions {
        &self.options
    }

    pub fn set_base_capabilities(&self, base: BackendCapabilities) {
        self.base.set(base);
    }

    pub fn set_parent_window(&self, handle: impl Into<String>) {
        *self.parent_window.borrow_mut() = handle.into();
    }

    pub fn set_file_dialog_fallback(&self, fallback: Option<FileDialogFallback>) {
        *self.file_dialog_fallback.borrow_mut() = fallback;
    }

    pub fn set_portal_session(&self, session: Option<PortalSessionFactory>) {
        *self.portal_session.borrow_mut() = session;
    }

    pub fn set_desktop_clipboard(&self, clipboard: Option<Box<dyn DesktopClipboard>>) {
        *self.clipboard.borrow_mut() = clipboard;
    }

    pub fn set_alert_presenter(&self, presenter: Option<AlertPresenter>) {
        *self.alert_presenter.borrow_mut() = presenter;
    }

    pub fn watch_sleep(&mut self, system_bus: &Connection) -> Result<(), dbus::Error> {
        self.sleep = Some(SleepWatch::new(system_bus)?);
        Ok(())
    }

    fn with_clipboard<T>(
        &self,
        act: impl FnOnce(&dyn DesktopClipboard) -> Result<T, ServiceError>,
    ) -> Result<T, ServiceError> {
        match self.clipboard.borrow().as_ref() {
            Some(clipboard) => act(clipboard.as_ref()),
            None => Err(ServiceError::Unsupported(Service::Clipboard)),
        }
    }

    fn speller(&self) -> Result<&Speller, ServiceError> {
        self.speller
            .get_or_init(Speller::from_env)
            .as_ref()
            .ok_or(ServiceError::Unsupported(Service::Spelling))
    }

    fn recent(&self) -> Result<RecentFiles, ServiceError> {
        if self.options.flatpak {
            return Err(ServiceError::Unsupported(Service::RecentFiles));
        }
        let info = self.app_info();
        let application = info.identifier.or(info.name).unwrap_or_default();
        RecentFiles::new(&XdgDirs::from_env(), &application)
            .ok_or(ServiceError::Failed(Service::RecentFiles))
    }

    pub fn set_screens(&self, screens: Option<ScreenSource>) {
        *self.screens.borrow_mut() = screens;
    }

    pub fn item_connections(&self) -> Vec<Connection> {
        let items = self.status_items.borrow();
        let own = items.iter().filter(|item| {
            self.connection
                .as_ref()
                .is_none_or(|shared| !item.connection().is_same(shared))
        });
        own.map(|item| item.connection().clone())
            .chain(self.sleep.as_ref().map(|sleep| sleep.connection().clone()))
            .collect()
    }

    pub fn set_active(&self, active: bool) {
        if self.active.replace(active) == active {
            return;
        }
        if active {
            self.reload_appearance();
        }
        self.events.borrow_mut().push_back(if active {
            DesktopEvent::Activated
        } else {
            DesktopEvent::Deactivated
        });
    }

    pub fn open_launch_arguments(&self, args: impl IntoIterator<Item = std::ffi::OsString>) {
        self.events.borrow_mut().extend(launch_events(args));
    }

    pub fn set_has_visible_windows(&self, visible: bool) {
        self.visible_windows.set(visible);
    }

    pub fn is_primary_instance(&self) -> Option<bool> {
        self.application
            .as_ref()
            .map(ApplicationService::is_primary)
    }

    pub fn notification_route(&self) -> Option<NotificationRoute> {
        self.notifier.as_ref().map(Notifier::route)
    }

    pub fn open_url(&self, url: &str) -> Result<(), DesktopError> {
        urls::open_url(
            self.connection.as_ref(),
            self.portal,
            &self.parent_window.borrow(),
            url,
        )
    }

    pub fn appearance(&self) -> SystemAppearance {
        self.appearance
            .as_ref()
            .map(AppearanceWatch::current)
            .unwrap_or_default()
    }

    pub fn system_prefers_dark(&self) -> bool {
        self.appearance().prefers_dark
    }

    pub fn accessibility_preferences(&self) -> AccessibilityPreferences {
        self.appearance().accessibility
    }

    pub fn take_appearance_changed(&self) -> bool {
        self.appearance
            .as_ref()
            .is_some_and(AppearanceWatch::take_changed)
    }

    pub fn reload_appearance(&self) {
        if let (Some(appearance), Some(connection)) = (&self.appearance, &self.connection) {
            appearance.reload(connection);
        }
    }

    pub fn update_desktop_font(&self) -> bool {
        let font = self.appearance().font_name;
        let mut applied = self.desktop_font.borrow_mut();
        if applied.as_ref() == Some(&font) {
            return false;
        }
        crate::set_desktop_font(font.as_deref());
        *applied = Some(font);
        true
    }

    pub fn set_status_item_visible(&self, visible: bool) -> Result<(), ServiceError> {
        self.status_items
            .borrow()
            .iter()
            .try_for_each(|item| item.set_visible(visible))
            .map_err(failed(Service::StatusItem))
    }

    pub fn status_item_name(&self) -> Option<String> {
        self.status_items
            .borrow()
            .first()
            .map(|item| item.bus_name().to_owned())
    }

    pub fn show_file_dialog(
        &self,
        request: &FileChooserRequest,
    ) -> Result<FileDialogResponse, ServiceError> {
        let mut request = request.clone();
        if request.parent_window.is_empty() {
            request
                .parent_window
                .clone_from(&self.parent_window.borrow());
        }
        let portal = if self.portal {
            let session = self.portal_session.borrow().as_ref().map(|begin| begin());
            choose_files(self.connection.as_ref(), &request, session.as_deref())
        } else {
            Err(FileChooserError::NoPortal)
        };
        match portal {
            Ok(response) => Ok(response),
            Err(FileChooserError::NoPortal) => match self.file_dialog_fallback.borrow().as_ref() {
                Some(fallback) => fallback(&request),
                None => Err(ServiceError::Unsupported(Service::FileDialogs)),
            },
            Err(FileChooserError::Failed(_)) => Err(ServiceError::Failed(Service::FileDialogs)),
        }
    }

    fn poll(&self) {
        if let (Some(notifier), Some(connection)) = (&self.notifier, &self.connection) {
            let failures = notifier.post_due(connection);
            self.events.borrow_mut().extend(failures);
            let clicks = notifier.take_events();
            self.events.borrow_mut().extend(clicks);
        }
        for item in self.status_items.borrow().iter() {
            item.poll();
        }
        if let Some(sleep) = &self.sleep {
            self.events.borrow_mut().extend(sleep.take_events());
        }
    }
}

impl ServiceBackend for NativeServices {
    fn capabilities(&self) -> BackendCapabilities {
        use Support::{Conditional, Supported, Unsupported};
        let mut capabilities = self.base.get();
        let bus = self.connection.is_some();
        capabilities.notifications = if self.notifier.is_some() {
            Supported
        } else {
            Unsupported
        };
        capabilities.status_items = match (bus, self.host.get()) {
            (false, _) => Unsupported,
            (true, true) => Supported,
            (true, false) => Conditional(Condition::StatusNotifierHost),
        };
        capabilities.open_urls = Supported;
        capabilities.system_appearance = if self.appearance.is_some() {
            Supported
        } else {
            Unsupported
        };
        let dialogs = self.portal || self.file_dialog_fallback.borrow().is_some();
        capabilities.native_dialogs = if dialogs { Supported } else { Unsupported };
        if self.clipboard.borrow().is_some() {
            capabilities.clipboard = Supported;
        }
        capabilities.power = Supported;
        capabilities.printing = crate::pdf_support();
        capabilities.font_files = crate::text_shaping_support();
        capabilities.spelling = if crate::ffi::enchant::Enchant::available() {
            Supported
        } else {
            Unsupported
        };
        capabilities.trash = if self.options.flatpak {
            Unsupported
        } else {
            Supported
        };
        capabilities.recent_files = capabilities.trash;
        if self.alert_presenter.borrow().is_some() {
            capabilities.alerts = Supported;
        }
        capabilities
    }

    fn clipboard_text(&self) -> Result<Option<String>, ServiceError> {
        let items = self.clipboard(&[DragFormat::Text])?;
        Ok(items.into_iter().find_map(|item| match item {
            DragItem::Text(text) => Some(text),
            _ => None,
        }))
    }

    fn set_clipboard_text(&self, text: &str) -> Result<(), ServiceError> {
        self.set_clipboard(&[DragItem::Text(text.to_owned())])
    }

    fn clipboard(&self, formats: &[DragFormat]) -> Result<Vec<DragItem>, ServiceError> {
        self.with_clipboard(|clipboard| clipboard.read(formats))
    }

    fn set_clipboard(&self, items: &[DragItem]) -> Result<(), ServiceError> {
        self.with_clipboard(|clipboard| clipboard.write(items))
    }

    fn clipboard_changes(&self) -> Result<u64, ServiceError> {
        self.with_clipboard(|clipboard| Ok(clipboard.changes()))
    }

    fn misspelled(&self, text: &str) -> Result<Vec<Range<usize>>, ServiceError> {
        Ok(self.speller()?.misspelled(text))
    }

    fn spelling_suggestions(&self, word: &str) -> Result<Vec<String>, ServiceError> {
        Ok(self.speller()?.suggestions(word))
    }

    fn learn_spelling(&self, word: &str) -> Result<(), ServiceError> {
        self.speller()?.learn(word);
        Ok(())
    }

    fn pdf(&self, job: &PrintJob) -> Result<Vec<u8>, ServiceError> {
        if job.title.contains('\0') {
            return Err(ServiceError::InvalidText);
        }
        crate::render_pdf(job).map_err(|_| ServiceError::Failed(Service::Printing))
    }

    fn print(&self, job: &PrintJob) -> Result<bool, ServiceError> {
        let connection = self
            .connection
            .as_ref()
            .filter(|_| self.portal)
            .ok_or(ServiceError::Unsupported(Service::Printing))?;
        let pdf = self.pdf(job)?;
        let session = self.portal_session.borrow().as_ref().map(|begin| begin());
        let bus_turn = || connection.turn(None);
        printing::print(
            connection,
            job,
            &pdf,
            &self.parent_window.borrow(),
            session.as_deref().unwrap_or(&bus_turn),
        )
        .map_err(|error| match error {
            portal::RequestError::NoPortal => ServiceError::Unsupported(Service::Printing),
            portal::RequestError::Failed(_) => ServiceError::Failed(Service::Printing),
        })
    }

    fn trash(&self, path: &Path) -> Result<(), ServiceError> {
        if self.options.flatpak {
            return Err(ServiceError::Unsupported(Service::Trash));
        }
        trash::move_to_trash(&XdgDirs::from_env(), path)
    }

    fn add_font_file(&self, path: &Path) -> Result<Vec<FontFamily>, ServiceError> {
        let families = crate::add_font_file(path);
        Ok(families
            .iter()
            .map(|name| FontFamily::named(name))
            .collect())
    }

    fn add_recent_file(&self, path: &Path) -> Result<(), ServiceError> {
        let list = self.recent()?;
        list.add(path, &XdgDirs::from_env())
            .map_err(|_| ServiceError::Failed(Service::RecentFiles))
    }

    fn recent_files(&self) -> Result<Vec<PathBuf>, ServiceError> {
        self.recent()?
            .files()
            .map_err(|_| ServiceError::Failed(Service::RecentFiles))
    }

    fn clear_recent_files(&self) -> Result<(), ServiceError> {
        self.recent()?
            .clear()
            .map_err(|_| ServiceError::Failed(Service::RecentFiles))
    }

    fn power(&self) -> Result<PowerState, ServiceError> {
        Ok(power::state_in(Path::new("/sys")))
    }

    fn idle_time(&self) -> Result<Duration, ServiceError> {
        self.connection
            .as_ref()
            .and_then(power::idle_time)
            .ok_or(ServiceError::Unsupported(Service::Power))
    }

    fn keep_awake(&self, awake: Awake, reason: &str) -> Result<KeepAwake, ServiceError> {
        let connection = self
            .connection
            .as_ref()
            .ok_or(ServiceError::Unsupported(Service::Power))?;
        let window = self.parent_window.borrow();
        let name = self.app_info().name.unwrap_or_default();
        power::keep_awake(connection, awake, reason, &window, &name)
            .ok_or(ServiceError::Failed(Service::Power))
    }

    fn alert(&self, request: &AlertRequest) -> Result<usize, ServiceError> {
        match self.alert_presenter.borrow().as_ref() {
            Some(present) => present(request),
            None => Err(ServiceError::Unsupported(Service::Alerts)),
        }
    }

    fn app_usage(&self) -> Option<AppUsage> {
        let usage = crate::process_usage().ok()?;
        Some(AppUsage {
            cpu: usage.cpu,
            memory: usage.footprint,
            peak_memory: usage.peak_rss,
        })
    }

    fn is_running(&self, process: u32) -> bool {
        Path::new("/proc").join(process.to_string()).exists()
    }

    fn app_info(&self) -> AppInfo {
        let id = &self.options.app_id;
        let desktop = XdgDirs::from_env().desktop_file(&format!("{id}.desktop"));
        let executable = || {
            let path = std::env::current_exe().ok()?;
            Some(path.file_name()?.to_string_lossy().into_owned())
        };
        AppInfo {
            name: desktop
                .and_then(|path| mimeapps::application_name(&path))
                .or_else(executable),
            identifier: (!id.is_empty()).then(|| id.clone()),
            version: None,
            build: None,
        }
    }

    fn notification_permission(&self) -> Result<NotificationPermission, ServiceError> {
        match self.notifier {
            Some(_) => Ok(NotificationPermission::Granted),
            None => Err(ServiceError::Unsupported(Service::Notifications)),
        }
    }

    fn request_notification_permission(&self) -> Result<(), ServiceError> {
        self.notification_permission().map(drop)
    }

    fn post_notification(&self, notification: &SystemNotification) -> Result<(), ServiceError> {
        let (Some(notifier), Some(connection)) = (&self.notifier, &self.connection) else {
            return Err(ServiceError::Unsupported(Service::Notifications));
        };
        notifier
            .post(connection, notification)
            .map_err(failed(Service::Notifications))
    }

    fn url_handler(&self, url: &str) -> Result<Option<String>, ServiceError> {
        let handler = urls::url_handler(url).map_err(open_error)?;
        Ok(handler.map(|path: PathBuf| {
            mimeapps::application_name(&path).unwrap_or_else(|| {
                path.file_stem().map_or_else(
                    || path.display().to_string(),
                    |stem| stem.to_string_lossy().into_owned(),
                )
            })
        }))
    }

    fn claim_links(&self, scheme: &str) -> Result<(), ServiceError> {
        if self.options.flatpak {
            return Err(ServiceError::Unsupported(Service::OpenUrls));
        }
        let program =
            std::env::current_exe().map_err(|_| ServiceError::Failed(Service::OpenUrls))?;
        let app = &self.options.app_id;
        links::claim_links_in(&XdgDirs::from_env(), app, &program, scheme).map_err(open_error)
    }

    fn claims_links(&self, scheme: &str) -> Result<bool, ServiceError> {
        let app = &self.options.app_id;
        links::claims_links_in(&XdgDirs::from_env(), app, scheme).map_err(open_error)
    }

    fn open_url(&self, url: &str) -> Result<(), ServiceError> {
        NativeServices::open_url(self, url).map_err(open_error)
    }

    fn open_path(&self, path: &Path) -> Result<(), ServiceError> {
        urls::open_path(path).map_err(open_error)
    }

    fn reveal_path(&self, path: &Path) -> Result<(), ServiceError> {
        urls::reveal_path(self.connection.as_ref(), path).map_err(open_error)
    }

    fn system_appearance(&self) -> Result<choscorui_core::SystemAppearance, ServiceError> {
        let appearance = self.appearance();
        Ok(choscorui_core::SystemAppearance {
            scheme: if appearance.prefers_dark {
                ColorScheme::Dark
            } else {
                ColorScheme::Light
            },
            accessibility: appearance.accessibility,
            accent: appearance.accent,
        })
    }

    fn set_status_items(&self, specs: &[StatusItemSpec]) -> Result<(), ServiceError> {
        let connection = self
            .connection
            .as_ref()
            .ok_or(ServiceError::Unsupported(Service::StatusItem))?;
        let failed = failed(Service::StatusItem);
        let dark = self.system_prefers_dark();
        let mut items = self.status_items.borrow_mut();
        items.retain(|item| {
            specs
                .iter()
                .any(|spec| spec.identifier == item.identifier())
        });
        for spec in specs {
            let shown = items
                .iter()
                .find(|item| item.identifier() == spec.identifier);
            if let Some(item) = shown {
                item.update(spec, dark).map_err(&failed)?;
                continue;
            }
            let own = if items
                .iter()
                .any(|item| item.connection().is_same(connection))
            {
                &connection.another().map_err(&failed)?
            } else {
                connection
            };
            let events = Rc::clone(&self.events);
            let item = StatusItem::new(own, &self.options.app_id, spec, dark, events);
            items.push(item.map_err(&failed)?);
        }
        Ok(())
    }

    fn remove_notification(&self, identifier: &str) -> Result<(), ServiceError> {
        let (Some(notifier), Some(connection)) = (&self.notifier, &self.connection) else {
            return Err(ServiceError::Unsupported(Service::Notifications));
        };
        notifier
            .remove(connection, identifier)
            .map_err(failed(Service::Notifications))
    }

    fn image_decoder(&self) -> Option<choscorui_core::ImageDecoder> {
        crate::image_codecs_support()
            .is_supported()
            .then_some(crate::decode_image)
    }

    fn screens(&self) -> Vec<Screen> {
        let screens = self.screens.borrow();
        screens
            .as_ref()
            .map(|screens| screens())
            .unwrap_or_default()
    }

    fn choose_files(&self, request: &FileDialogRequest) -> Result<Vec<PathBuf>, ServiceError> {
        let request = FileChooserRequest::from_request(request, &self.parent_window.borrow());
        self.show_file_dialog(&request)
            .map(|response| response.paths().to_vec())
    }

    fn take_events(&self) -> Vec<DesktopEvent> {
        self.poll();
        self.events.borrow_mut().drain(..).collect()
    }
}
