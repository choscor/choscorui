use crate::{
    AccessibilityPreferences, AlertRequest, AppInfo, AppUsage, Awake, BackendCapabilities, Color,
    ColorScheme, Condition, CrashReport, DragFormat, DragItem, FontFamily, Image, ImageDecoder,
    KeepAwake, Log, MediaPlayer, MediaSource, MenuCommandId, MenuSpec, Point, PowerState, PrintJob,
    Rect, Screen, Support, SystemNotification,
};
use std::cell::{Cell, RefCell};
use std::ops::Range;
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
    AppIcon,
    Spelling,
    Printing,
    Media,
    Alerts,
    Trash,
    Sharing,
    RecentFiles,
    Power,
    Authentication,
    FontFiles,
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
            Self::AppIcon => "the app icon",
            Self::Spelling => "the spelling checker",
            Self::Printing => "printing",
            Self::Media => "media playback",
            Self::Alerts => "system alerts",
            Self::Trash => "the trash",
            Self::Sharing => "sharing",
            Self::RecentFiles => "the list of recent files",
            Self::Power => "power information",
            Self::Authentication => "authentication",
            Self::FontFiles => "font files",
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
            Self::AppIcon => capabilities.app_icon,
            Self::Spelling => capabilities.spelling,
            Self::Printing => capabilities.printing,
            Self::Media => capabilities.media,
            Self::Alerts => capabilities.alerts,
            Self::Trash => capabilities.trash,
            Self::Sharing => capabilities.sharing,
            Self::RecentFiles => capabilities.recent_files,
            Self::Power => capabilities.power,
            Self::Authentication => capabilities.authentication,
            Self::FontFiles => capabilities.font_files,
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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Attention {
    Once,
    UntilActive,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NotificationDelivery {
    Posted,
    AwaitingPermission,
}

#[derive(Clone, Debug, PartialEq)]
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
        reply: Option<String>,
    },
    NotificationPosted {
        identifier: String,
        result: Result<(), ServiceError>,
    },
    StatusMenu(MenuCommandId),
    StatusClicked {
        identifier: String,
        frame: Rect,
    },
    DockMenu(MenuCommandId),
    Sleeping,
    Woke,
    Authenticated {
        granted: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct StatusItemSpec {
    pub identifier: String,
    pub title: String,
    pub tooltip: Option<String>,
    pub menu: Option<MenuSpec>,
    pub image: Option<Image>,
    pub template: bool,
}

impl StatusItemSpec {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            identifier: String::new(),
            title: title.into(),
            tooltip: None,
            menu: None,
            image: None,
            template: false,
        }
    }

    #[must_use]
    pub fn identifier(mut self, identifier: impl Into<String>) -> Self {
        self.identifier = identifier.into();
        self
    }

    #[must_use]
    pub fn image(mut self, image: Image) -> Self {
        self.image = Some(image);
        self
    }

    #[must_use]
    pub fn template_image(mut self, image: Image) -> Self {
        self.template = true;
        self.image(image)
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
    pub folder: Option<PathBuf>,
    pub confirm: Option<String>,
}

impl FileDialogRequest {
    pub fn new(kind: FileDialogKind) -> Self {
        Self {
            kind,
            title: None,
            allowed_types: Vec::new(),
            suggested_name: None,
            folder: None,
            confirm: None,
        }
    }

    #[must_use]
    pub fn folder(mut self, folder: impl Into<PathBuf>) -> Self {
        self.folder = Some(folder.into());
        self
    }

    #[must_use]
    pub fn confirm(mut self, label: impl Into<String>) -> Self {
        self.confirm = Some(label.into());
        self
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
    pub accent: Option<Color>,
}

impl Default for SystemAppearance {
    fn default() -> Self {
        Self {
            scheme: ColorScheme::Light,
            accessibility: AccessibilityPreferences::default(),
            accent: None,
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

    fn claim_links(&self, scheme: &str) -> Result<(), ServiceError> {
        let _ = scheme;
        Err(ServiceError::Unsupported(Service::OpenUrls))
    }

    fn claims_links(&self, scheme: &str) -> Result<bool, ServiceError> {
        let _ = scheme;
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

    fn set_status_items(&self, items: &[StatusItemSpec]) -> Result<(), ServiceError> {
        let _ = items;
        Err(ServiceError::Unsupported(Service::StatusItem))
    }

    fn remove_notification(&self, identifier: &str) -> Result<(), ServiceError> {
        let _ = identifier;
        Err(ServiceError::Unsupported(Service::Notifications))
    }

    fn set_badge(&self, text: Option<&str>) -> Result<(), ServiceError> {
        let _ = text;
        Err(ServiceError::Unsupported(Service::AppIcon))
    }

    fn set_progress(&self, fraction: Option<f64>) -> Result<(), ServiceError> {
        let _ = fraction;
        Err(ServiceError::Unsupported(Service::AppIcon))
    }

    fn request_attention(&self, attention: Attention) -> Result<(), ServiceError> {
        let _ = attention;
        Err(ServiceError::Unsupported(Service::AppIcon))
    }

    fn set_dock_menu(&self, menu: Option<&MenuSpec>) -> Result<(), ServiceError> {
        let _ = menu;
        Err(ServiceError::Unsupported(Service::AppIcon))
    }

    fn set_dock_visible(&self, visible: bool) -> Result<(), ServiceError> {
        let _ = visible;
        Err(ServiceError::Unsupported(Service::AppIcon))
    }

    fn misspelled(&self, text: &str) -> Result<Vec<Range<usize>>, ServiceError> {
        let _ = text;
        Err(ServiceError::Unsupported(Service::Spelling))
    }

    fn spelling_suggestions(&self, word: &str) -> Result<Vec<String>, ServiceError> {
        let _ = word;
        Err(ServiceError::Unsupported(Service::Spelling))
    }

    fn learn_spelling(&self, word: &str) -> Result<(), ServiceError> {
        let _ = word;
        Err(ServiceError::Unsupported(Service::Spelling))
    }

    fn pdf(&self, job: &PrintJob) -> Result<Vec<u8>, ServiceError> {
        let _ = job;
        Err(ServiceError::Unsupported(Service::Printing))
    }

    fn print(&self, job: &PrintJob) -> Result<bool, ServiceError> {
        let _ = job;
        Err(ServiceError::Unsupported(Service::Printing))
    }

    fn media_player(&self, source: &MediaSource) -> Result<Rc<dyn MediaPlayer>, ServiceError> {
        let _ = source;
        Err(ServiceError::Unsupported(Service::Media))
    }

    fn clipboard(&self, formats: &[DragFormat]) -> Result<Vec<DragItem>, ServiceError> {
        let _ = formats;
        Err(ServiceError::Unsupported(Service::Clipboard))
    }

    fn set_clipboard(&self, items: &[DragItem]) -> Result<(), ServiceError> {
        let _ = items;
        Err(ServiceError::Unsupported(Service::Clipboard))
    }

    fn clipboard_changes(&self) -> Result<u64, ServiceError> {
        Err(ServiceError::Unsupported(Service::Clipboard))
    }

    fn trash(&self, path: &Path) -> Result<(), ServiceError> {
        let _ = path;
        Err(ServiceError::Unsupported(Service::Trash))
    }

    fn share(&self, items: &[DragItem], from: Rect) -> Result<(), ServiceError> {
        let _ = items;
        let _ = from;
        Err(ServiceError::Unsupported(Service::Sharing))
    }

    fn add_recent_file(&self, path: &Path) -> Result<(), ServiceError> {
        let _ = path;
        Err(ServiceError::Unsupported(Service::RecentFiles))
    }

    fn recent_files(&self) -> Result<Vec<PathBuf>, ServiceError> {
        Err(ServiceError::Unsupported(Service::RecentFiles))
    }

    fn clear_recent_files(&self) -> Result<(), ServiceError> {
        Err(ServiceError::Unsupported(Service::RecentFiles))
    }

    fn power(&self) -> Result<PowerState, ServiceError> {
        Err(ServiceError::Unsupported(Service::Power))
    }

    fn idle_time(&self) -> Result<Duration, ServiceError> {
        Err(ServiceError::Unsupported(Service::Power))
    }

    fn keep_awake(&self, awake: Awake, reason: &str) -> Result<KeepAwake, ServiceError> {
        let _ = awake;
        let _ = reason;
        Err(ServiceError::Unsupported(Service::Power))
    }

    fn authenticate(&self, reason: &str) -> Result<(), ServiceError> {
        let _ = reason;
        Err(ServiceError::Unsupported(Service::Authentication))
    }

    fn add_font_file(&self, path: &Path) -> Result<Vec<FontFamily>, ServiceError> {
        let _ = path;
        Err(ServiceError::Unsupported(Service::FontFiles))
    }

    fn alert(&self, request: &AlertRequest) -> Result<usize, ServiceError> {
        let _ = request;
        Err(ServiceError::Unsupported(Service::Alerts))
    }

    fn app_info(&self) -> AppInfo {
        AppInfo::default()
    }

    fn app_usage(&self) -> Option<AppUsage> {
        None
    }

    fn is_running(&self, process: u32) -> bool {
        let _ = process;
        false
    }

    fn screens(&self) -> Vec<Screen> {
        Vec::new()
    }

    fn pointer_position(&self) -> Option<Point> {
        None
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

type Authenticated = Box<dyn FnOnce(bool)>;

#[derive(Clone)]
pub struct Services {
    backend: Rc<dyn ServiceBackend>,
    capabilities: BackendCapabilities,
    status_items: Rc<RefCell<Vec<StatusItemSpec>>>,
    waiting: Rc<RefCell<Vec<SystemNotification>>>,
    listeners: Rc<RefCell<Vec<WeakListener>>>,
    dialog_time: Rc<Cell<Duration>>,
    authenticating: Rc<RefCell<Option<Authenticated>>>,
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
            status_items: Rc::default(),
            waiting: Rc::default(),
            listeners: Rc::default(),
            dialog_time: Rc::default(),
            authenticating: Rc::default(),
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
            if let DesktopEvent::Authenticated { granted } = event {
                let done = self.authenticating.borrow_mut().take();
                if let Some(done) = done {
                    done(*granted);
                }
            }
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

    pub fn claim_links(&self, scheme: &str) -> Result<(), ServiceError> {
        self.check(Service::OpenUrls)?.claim_links(scheme)
    }

    pub fn claims_links(&self, scheme: &str) -> Result<bool, ServiceError> {
        self.check(Service::OpenUrls)?.claims_links(scheme)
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
        let mut items = self.status_items.borrow().clone();
        match item {
            None => items.clear(),
            Some(item) => match items
                .iter_mut()
                .find(|shown| shown.identifier == item.identifier)
            {
                Some(shown) => *shown = item,
                None => items.push(item),
            },
        }
        self.show_status_items(items)
    }

    pub fn remove_status_item(&self, identifier: &str) -> Result<(), ServiceError> {
        let mut items = self.status_items.borrow().clone();
        items.retain(|item| item.identifier != identifier);
        self.show_status_items(items)
    }

    fn show_status_items(&self, items: Vec<StatusItemSpec>) -> Result<(), ServiceError> {
        self.check(Service::StatusItem)?.set_status_items(&items)?;
        *self.status_items.borrow_mut() = items;
        Ok(())
    }

    pub fn status_item(&self) -> Option<StatusItemSpec> {
        self.status_items.borrow().first().cloned()
    }

    pub fn status_items(&self) -> Vec<StatusItemSpec> {
        self.status_items.borrow().clone()
    }

    pub fn remove_notification(&self, identifier: &str) -> Result<(), ServiceError> {
        let backend = self.check(Service::Notifications)?;
        self.waiting
            .borrow_mut()
            .retain(|waiting| waiting.identifier != identifier);
        backend.remove_notification(identifier)
    }

    pub fn set_badge(&self, text: Option<&str>) -> Result<(), ServiceError> {
        self.check(Service::AppIcon)?.set_badge(text)
    }

    pub fn set_progress(&self, fraction: Option<f64>) -> Result<(), ServiceError> {
        let fraction = fraction.map(|value| {
            if value.is_nan() {
                0.0
            } else {
                value.clamp(0.0, 1.0)
            }
        });
        self.check(Service::AppIcon)?.set_progress(fraction)
    }

    pub fn request_attention(&self, attention: Attention) -> Result<(), ServiceError> {
        self.check(Service::AppIcon)?.request_attention(attention)
    }

    pub fn set_dock_menu(&self, menu: Option<&MenuSpec>) -> Result<(), ServiceError> {
        self.check(Service::AppIcon)?.set_dock_menu(menu)
    }

    pub fn set_dock_visible(&self, visible: bool) -> Result<(), ServiceError> {
        self.check(Service::AppIcon)?.set_dock_visible(visible)
    }

    pub fn misspelled(&self, text: &str) -> Result<Vec<Range<usize>>, ServiceError> {
        self.check(Service::Spelling)?.misspelled(text)
    }

    pub fn spelling_suggestions(&self, word: &str) -> Result<Vec<String>, ServiceError> {
        self.check(Service::Spelling)?.spelling_suggestions(word)
    }

    pub fn learn_spelling(&self, word: &str) -> Result<(), ServiceError> {
        self.check(Service::Spelling)?.learn_spelling(word)
    }

    pub fn pdf(&self, job: &PrintJob) -> Result<Vec<u8>, ServiceError> {
        self.check(Service::Printing)?.pdf(job)
    }

    pub fn print(&self, job: &PrintJob) -> Result<bool, ServiceError> {
        self.check(Service::Printing)?.print(job)
    }

    pub fn media_player(&self, source: &MediaSource) -> Result<Rc<dyn MediaPlayer>, ServiceError> {
        self.check(Service::Media)?.media_player(source)
    }

    pub fn clipboard(&self, formats: &[DragFormat]) -> Result<Vec<DragItem>, ServiceError> {
        self.check(Service::Clipboard)?.clipboard(formats)
    }

    pub fn set_clipboard(&self, items: &[DragItem]) -> Result<(), ServiceError> {
        self.check(Service::Clipboard)?.set_clipboard(items)
    }

    pub fn clipboard_changes(&self) -> Result<u64, ServiceError> {
        self.check(Service::Clipboard)?.clipboard_changes()
    }

    pub fn trash(&self, path: &Path) -> Result<(), ServiceError> {
        self.check(Service::Trash)?.trash(path)
    }

    pub fn share(&self, items: &[DragItem], from: Rect) -> Result<(), ServiceError> {
        self.check(Service::Sharing)?.share(items, from)
    }

    pub fn add_recent_file(&self, path: &Path) -> Result<(), ServiceError> {
        self.check(Service::RecentFiles)?.add_recent_file(path)
    }

    pub fn recent_files(&self) -> Result<Vec<PathBuf>, ServiceError> {
        self.check(Service::RecentFiles)?.recent_files()
    }

    pub fn clear_recent_files(&self) -> Result<(), ServiceError> {
        self.check(Service::RecentFiles)?.clear_recent_files()
    }

    pub fn power(&self) -> Result<PowerState, ServiceError> {
        self.check(Service::Power)?.power()
    }

    pub fn idle_time(&self) -> Result<Duration, ServiceError> {
        self.check(Service::Power)?.idle_time()
    }

    pub fn keep_awake(&self, awake: Awake, reason: &str) -> Result<KeepAwake, ServiceError> {
        self.check(Service::Power)?.keep_awake(awake, reason)
    }

    pub fn authenticate(
        &self,
        reason: &str,
        done: impl FnOnce(bool) + 'static,
    ) -> Result<(), ServiceError> {
        let backend = self.check(Service::Authentication)?;
        if self.authenticating.borrow().is_some() {
            return Err(ServiceError::Failed(Service::Authentication));
        }
        backend.authenticate(reason)?;
        *self.authenticating.borrow_mut() = Some(Box::new(done));
        Ok(())
    }

    pub fn add_font_file(&self, path: impl AsRef<Path>) -> Result<Vec<FontFamily>, ServiceError> {
        let families = self
            .check(Service::FontFiles)?
            .add_font_file(path.as_ref())?;
        if families.is_empty() {
            return Err(ServiceError::Failed(Service::FontFiles));
        }
        Ok(families)
    }

    pub fn alert(&self, request: &AlertRequest) -> Result<usize, ServiceError> {
        let backend = self.check(Service::Alerts)?;
        self.during_dialog(|| backend.alert(request))
    }

    pub fn app_info(&self) -> AppInfo {
        self.backend.app_info()
    }

    pub fn app_usage(&self) -> Option<AppUsage> {
        self.backend.app_usage()
    }

    pub fn last_crash(&self, log: &Log) -> Option<CrashReport> {
        log.last_crash(|process| self.backend.is_running(process))
    }

    pub fn screens(&self) -> Vec<Screen> {
        self.backend.screens()
    }

    pub fn pointer_position(&self) -> Option<Point> {
        self.backend.pointer_position()
    }

    pub fn choose_files(&self, request: &FileDialogRequest) -> Result<Vec<PathBuf>, ServiceError> {
        let backend = self.check(Service::FileDialogs)?;
        self.during_dialog(|| backend.choose_files(request))
    }

    fn during_dialog<T>(&self, show: impl FnOnce() -> T) -> T {
        let opened = Instant::now();
        let answer = show();
        self.dialog_time
            .set(self.dialog_time.get() + opened.elapsed());
        answer
    }

    pub fn dialog_time(&self) -> Duration {
        self.dialog_time.get()
    }
}
