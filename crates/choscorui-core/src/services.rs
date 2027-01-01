use crate::{
    AccessibilityPreferences, BackendCapabilities, ColorScheme, Condition, ImageDecoder,
    MenuCommandId, MenuSpec, Support,
};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Service {
    Clipboard,
    Notifications,
    StatusItem,
    OpenUrls,
    FileDialogs,
    SystemAppearance,
}

impl Service {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Clipboard => "the clipboard",
            Self::Notifications => "notifications",
            Self::StatusItem => "the status item",
            Self::OpenUrls => "URL handlers",
            Self::FileDialogs => "file dialogs",
            Self::SystemAppearance => "the system appearance",
        }
    }

    fn support(self, capabilities: &BackendCapabilities) -> Support {
        match self {
            Self::Clipboard => capabilities.clipboard,
            Self::Notifications => capabilities.notifications,
            Self::StatusItem => capabilities.status_items,
            Self::OpenUrls => capabilities.open_urls,
            Self::FileDialogs => capabilities.native_dialogs,
            Self::SystemAppearance => capabilities.system_appearance,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ServiceError {
    Unsupported(Service),
    Unavailable {
        service: Service,
        condition: Condition,
    },
    PermissionDenied,
    InvalidText,
    InvalidUrl,
    NoHandler,
    Failed(Service),
}

impl std::fmt::Display for ServiceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unsupported(service) => {
                write!(f, "this backend does not support {}", service.name())
            }
            Self::Unavailable { service, condition } => {
                write!(f, "{condition} for {}", service.name())
            }
            Self::PermissionDenied => f.write_str("the user has not granted permission"),
            Self::InvalidText => f.write_str("text contains an interior NUL character"),
            Self::InvalidUrl => f.write_str("the URL is not valid"),
            Self::NoHandler => f.write_str("no application opens this item"),
            Self::Failed(service) => write!(f, "{} failed", service.name()),
        }
    }
}

impl std::error::Error for ServiceError {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NotificationPermission {
    NotRequested,
    Pending,
    Granted,
    Denied,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SystemNotification {
    pub identifier: String,
    pub title: String,
    pub body: String,
}

impl SystemNotification {
    pub fn new(
        identifier: impl Into<String>,
        title: impl Into<String>,
        body: impl Into<String>,
    ) -> Self {
        Self {
            identifier: identifier.into(),
            title: title.into(),
            body: body.into(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NotificationDelivery {
    Posted,
    AwaitingPermission,
}

#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum DesktopEvent {
    Activated,
    Deactivated,
    QuitRequested,
    Reopen {
        has_visible_windows: bool,
    },
    OpenFiles(Vec<PathBuf>),
    OpenUrls(Vec<String>),
    NotificationActivated {
        identifier: String,
        action: String,
    },
    NotificationPosted {
        identifier: String,
        result: Result<(), ServiceError>,
    },
    StatusMenu(MenuCommandId),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StatusItemSpec {
    pub title: String,
    pub tooltip: Option<String>,
    pub menu: Option<MenuSpec>,
}

impl StatusItemSpec {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            tooltip: None,
            menu: None,
        }
    }

    #[must_use]
    pub fn menu(mut self, menu: MenuSpec) -> Self {
        self.menu = Some(menu);
        self
    }

    #[must_use]
    pub fn tooltip(mut self, tooltip: impl Into<String>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FileDialogKind {
    Open,
    OpenMany,
    Directory,
    Save,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FileDialogRequest {
    pub kind: FileDialogKind,
    pub title: Option<String>,
    pub allowed_types: Vec<String>,
    pub suggested_name: Option<String>,
}

impl FileDialogRequest {
    pub fn new(kind: FileDialogKind) -> Self {
        Self {
            kind,
            title: None,
            allowed_types: Vec::new(),
            suggested_name: None,
        }
    }

    #[must_use]
    pub fn allowed_types(mut self, types: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.allowed_types = types.into_iter().map(Into::into).collect();
        self
    }

    #[must_use]
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    #[must_use]
    pub fn suggested_name(mut self, name: impl Into<String>) -> Self {
        self.suggested_name = Some(name.into());
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SystemAppearance {
    pub scheme: ColorScheme,
    pub accessibility: AccessibilityPreferences,
}

impl Default for SystemAppearance {
    fn default() -> Self {
        Self {
            scheme: ColorScheme::Light,
            accessibility: AccessibilityPreferences::default(),
        }
    }
}

pub trait ServiceBackend {
    fn capabilities(&self) -> BackendCapabilities;

    fn clipboard_text(&self) -> Result<Option<String>, ServiceError> {
        Err(ServiceError::Unsupported(Service::Clipboard))
    }

    fn set_clipboard_text(&self, text: &str) -> Result<(), ServiceError> {
        let _ = text;
        Err(ServiceError::Unsupported(Service::Clipboard))
    }

    fn notification_permission(&self) -> Result<NotificationPermission, ServiceError> {
        Err(ServiceError::Unsupported(Service::Notifications))
    }

    fn request_notification_permission(&self) -> Result<(), ServiceError> {
        Err(ServiceError::Unsupported(Service::Notifications))
    }

    fn post_notification(&self, notification: &SystemNotification) -> Result<(), ServiceError> {
        let _ = notification;
        Err(ServiceError::Unsupported(Service::Notifications))
    }

    fn url_handler(&self, url: &str) -> Result<Option<String>, ServiceError> {
        let _ = url;
        Err(ServiceError::Unsupported(Service::OpenUrls))
    }

    fn open_url(&self, url: &str) -> Result<(), ServiceError> {
        let _ = url;
        Err(ServiceError::Unsupported(Service::OpenUrls))
    }

    fn open_path(&self, path: &Path) -> Result<(), ServiceError> {
        let _ = path;
        Err(ServiceError::Unsupported(Service::OpenUrls))
    }

    fn reveal_path(&self, path: &Path) -> Result<(), ServiceError> {
        let _ = path;
        Err(ServiceError::Unsupported(Service::OpenUrls))
    }

    fn system_appearance(&self) -> Result<SystemAppearance, ServiceError> {
        Err(ServiceError::Unsupported(Service::SystemAppearance))
    }

    fn image_decoder(&self) -> Option<ImageDecoder> {
        None
    }

    fn set_status_item(&self, item: Option<&StatusItemSpec>) -> Result<(), ServiceError> {
        let _ = item;
        Err(ServiceError::Unsupported(Service::StatusItem))
    }

    fn choose_files(&self, request: &FileDialogRequest) -> Result<Vec<PathBuf>, ServiceError> {
        let _ = request;
        Err(ServiceError::Unsupported(Service::FileDialogs))
    }

    fn take_events(&self) -> Vec<DesktopEvent> {
        Vec::new()
    }
}

pub type DesktopListener = Rc<dyn Fn(&DesktopEvent)>;

type WeakListener = Weak<dyn Fn(&DesktopEvent)>;

struct Headless;

impl ServiceBackend for Headless {
    fn capabilities(&self) -> BackendCapabilities {
        BackendCapabilities::none("headless")
    }
}

#[derive(Clone)]
pub struct Services {
    backend: Rc<dyn ServiceBackend>,
    capabilities: BackendCapabilities,
    status_item: Rc<RefCell<Option<StatusItemSpec>>>,
    waiting: Rc<RefCell<Vec<SystemNotification>>>,
    listeners: Rc<RefCell<Vec<WeakListener>>>,
    dialog_time: Rc<Cell<Duration>>,
}

impl Default for Services {
    fn default() -> Self {
        Self::none()
    }
}

impl std::fmt::Debug for Services {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Services")
            .field("backend", &self.capabilities.backend)
            .finish_non_exhaustive()
    }
}

impl Services {
    pub fn new(backend: Rc<dyn ServiceBackend>) -> Self {
        Self {
            capabilities: backend.capabilities(),
            backend,
            status_item: Rc::default(),
            waiting: Rc::default(),
            listeners: Rc::default(),
            dialog_time: Rc::default(),
        }
    }

    pub fn none() -> Self {
        Self::new(Rc::new(Headless))
    }

    pub fn capabilities(&self) -> BackendCapabilities {
        self.capabilities
    }

    fn check(&self, service: Service) -> Result<&dyn ServiceBackend, ServiceError> {
        match service.support(&self.capabilities) {
            Support::Supported => Ok(&*self.backend),
            Support::Unsupported => Err(ServiceError::Unsupported(service)),
            Support::Conditional(condition) => {
                Err(ServiceError::Unavailable { service, condition })
            }
        }
    }

    pub fn clipboard_text(&self) -> Result<Option<String>, ServiceError> {
        self.check(Service::Clipboard)?.clipboard_text()
    }

    pub fn set_clipboard_text(&self, text: &str) -> Result<(), ServiceError> {
        self.check(Service::Clipboard)?.set_clipboard_text(text)
    }

    pub fn notification_permission(&self) -> Result<NotificationPermission, ServiceError> {
        self.check(Service::Notifications)?
            .notification_permission()
    }

    pub fn request_notification_permission(&self) -> Result<(), ServiceError> {
        self.check(Service::Notifications)?
            .request_notification_permission()
    }

    pub fn post_notification(
        &self,
        notification: &SystemNotification,
    ) -> Result<NotificationDelivery, ServiceError> {
        let backend = self.check(Service::Notifications)?;
        match backend.notification_permission()? {
            NotificationPermission::Granted => backend
                .post_notification(notification)
                .map(|()| NotificationDelivery::Posted),
            NotificationPermission::Denied => Err(ServiceError::PermissionDenied),
            permission => {
                if permission == NotificationPermission::NotRequested {
                    backend.request_notification_permission()?;
                }
                let mut waiting = self.waiting.borrow_mut();
                waiting.retain(|other| other.identifier != notification.identifier);
                waiting.push(notification.clone());
                Ok(NotificationDelivery::AwaitingPermission)
            }
        }
    }

    pub fn listen(&self, listener: &DesktopListener) {
        let mut listeners = self.listeners.borrow_mut();
        listeners.retain(|kept| kept.strong_count() > 0);
        listeners.push(Rc::downgrade(listener));
    }

    pub fn poll(&self) {
        let mut events = self.post_waiting();
        events.extend(self.backend.take_events());
        if events.is_empty() {
            return;
        }
        let listeners: Vec<DesktopListener> = self
            .listeners
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .collect();
        for event in &events {
            for listener in &listeners {
                listener(event);
            }
        }
    }

    fn post_waiting(&self) -> Vec<DesktopEvent> {
        if self.waiting.borrow().is_empty() {
            return Vec::new();
        }
        let refused = match self.backend.notification_permission() {
            Ok(NotificationPermission::Granted) => None,
            Ok(NotificationPermission::Denied) => Some(ServiceError::PermissionDenied),
            Ok(_) => return Vec::new(),
            Err(error) => Some(error),
        };
        let waiting = std::mem::take(&mut *self.waiting.borrow_mut());
        waiting
            .into_iter()
            .map(|notification| DesktopEvent::NotificationPosted {
                result: match &refused {
                    Some(error) => Err(error.clone()),
                    None => self.backend.post_notification(&notification),
                },
                identifier: notification.identifier,
            })
            .collect()
    }

    pub fn url_handler(&self, url: &str) -> Result<Option<String>, ServiceError> {
        self.check(Service::OpenUrls)?.url_handler(url)
    }

    pub fn image_decoder(&self) -> Option<ImageDecoder> {
        self.backend.image_decoder()
    }

    pub fn open_url(&self, url: &str) -> Result<(), ServiceError> {
        self.check(Service::OpenUrls)?.open_url(url)
    }

    pub fn open_path(&self, path: impl AsRef<Path>) -> Result<(), ServiceError> {
        self.check(Service::OpenUrls)?.open_path(path.as_ref())
    }

    pub fn reveal_path(&self, path: impl AsRef<Path>) -> Result<(), ServiceError> {
        self.check(Service::OpenUrls)?.reveal_path(path.as_ref())
    }

    pub fn system_appearance(&self) -> Result<SystemAppearance, ServiceError> {
        self.check(Service::SystemAppearance)?.system_appearance()
    }

    pub fn set_status_item(&self, item: Option<StatusItemSpec>) -> Result<(), ServiceError> {
        self.check(Service::StatusItem)?
            .set_status_item(item.as_ref())?;
        *self.status_item.borrow_mut() = item;
        Ok(())
    }

    pub fn status_item(&self) -> Option<StatusItemSpec> {
        self.status_item.borrow().clone()
    }

    pub fn choose_files(&self, request: &FileDialogRequest) -> Result<Vec<PathBuf>, ServiceError> {
        let backend = self.check(Service::FileDialogs)?;
        let opened = Instant::now();
        let chosen = backend.choose_files(request);
        self.dialog_time
            .set(self.dialog_time.get() + opened.elapsed());
        chosen
    }

    pub fn dialog_time(&self) -> Duration {
        self.dialog_time.get()
    }
}
