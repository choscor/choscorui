use super::*;
use crate::ffi::Obj;
use crate::ffi::appkit::{
    APPLICATION_DELEGATE, BUTTON_TITLE, CORE_EVENT_CLASS, ChoscoruiV2AppDelegate,
    IS_STATUS_ITEM_VISIBLE, NSApplication, NSStatusItem, OPEN_URLS, QUIT_EVENT, QUIT_EVENT_ID,
    REMOVE_STATUS_ITEM, REVEAL_URLS, SET_APPLICATION_DELEGATE, SET_BUTTON_TITLE,
    SET_STATUS_ITEM_MENU, SET_STATUS_ITEM_VISIBLE, SET_TOOL_TIP, SHARED_APPLICATION,
    SHARED_WORKSPACE, SHOULD_HANDLE_REOPEN, STATUS_ITEM_BUTTON, STATUS_ITEM_WITH_LENGTH,
    SYSTEM_STATUS_BAR, URL_FOR_APPLICATION_TO_OPEN_URL, WORKSPACE_OPEN_URL,
};
use crate::ffi::block::{AuthorizationArgs, AuthorizationHandler, Block, GlobalBlock};
use crate::ffi::encode::Bool;
use crate::ffi::foundation::{
    ABSOLUTE_STRING, BUNDLE_IDENTIFIER, FILE_URL_WITH_PATH, IS_FILE_URL, MAIN_BUNDLE,
    NSAppleEventDescriptor, NSArray, NSNotification, NSObject, NSString, NsUrl, PATH, SCHEME,
    SET_APPLE_EVENT_HANDLER, SHARED_APPLE_EVENT_MANAGER, TextError, URL_WITH_STRING, array_items,
    string,
};
use crate::ffi::retained::{ProcessObject, Retained, alloc_init};
use crate::ffi::user_notifications::{
    ADD_NOTIFICATION_REQUEST, AUTHORIZATION_ALERT, AUTHORIZATION_BADGE, AUTHORIZATION_SOUND,
    CURRENT_NOTIFICATION_CENTER, DEFAULT_SOUND, NEW_CONTENT, NOTIFICATION_REQUEST,
    PRESENTATION_BANNER, PRESENTATION_LIST, PRESENTATION_SOUND, REQUEST_AUTHORIZATION,
    REQUEST_IDENTIFIER, REQUEST_WITH_IDENTIFIER, RESPONSE_ACTION_IDENTIFIER, RESPONSE_NOTIFICATION,
    SET_CENTER_DELEGATE, SET_CONTENT_BODY, SET_CONTENT_SOUND, SET_CONTENT_TITLE, UNNotification,
    UNNotificationResponse, UNUserNotificationCenter,
};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AppEvent {
    Activated,
    Deactivated,
    QuitRequested,
    Reopen { has_visible_windows: bool },
    OpenFiles(Vec<PathBuf>),
    OpenUrls(Vec<String>),
    NotificationActivated { identifier: String, action: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DesktopError {
    InvalidUrl,
    NoHandler,
    RequiresAppBundle,
    PermissionDenied,
    InvalidText,
    AppKitUnavailable,
}

impl std::fmt::Display for DesktopError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidUrl => f.write_str("the URL is not valid"),
            Self::NoHandler => f.write_str("no application is registered for this URL"),
            Self::RequiresAppBundle => f.write_str(
                "this feature needs the process to run from an app bundle with a bundle identifier",
            ),
            Self::PermissionDenied => f.write_str("the user has not granted permission"),
            Self::InvalidText => f.write_str("text contains an interior NUL character"),
            Self::AppKitUnavailable => f.write_str("AppKit is unavailable"),
        }
    }
}

impl std::error::Error for DesktopError {}

impl From<Error> for DesktopError {
    fn from(error: Error) -> Self {
        match error {
            Error::InvalidTitle => Self::InvalidText,
            _ => Self::AppKitUnavailable,
        }
    }
}

fn app_events() -> &'static Mutex<VecDeque<AppEvent>> {
    static EVENTS: OnceLock<Mutex<VecDeque<AppEvent>>> = OnceLock::new();
    EVENTS.get_or_init(|| Mutex::new(VecDeque::new()))
}

pub(crate) fn take_app_events() -> Vec<AppEvent> {
    app_events()
        .lock()
        .map(|mut events| events.drain(..).collect())
        .unwrap_or_default()
}

fn push_event(event: AppEvent) {
    if let Ok(mut events) = app_events().lock() {
        events.push_back(event);
    }
}

fn urls_from_array(urls: &Obj<NSArray>) -> (Vec<PathBuf>, Vec<String>) {
    let mut files = Vec::new();
    let mut others = Vec::new();
    for url in array_items(urls).filter_map(|url| url.downcast::<NsUrl>()) {
        if IS_FILE_URL.send(url, ()) {
            if let Some(path) = PATH.send(url, ()).and_then(|path| string(&path)) {
                files.push(PathBuf::from(path));
            }
        } else if let Some(text) = ABSOLUTE_STRING.send(url, ()).and_then(|text| string(&text)) {
            others.push(text);
        }
    }
    (files, others)
}

pub(crate) fn app_did_become_active(
    _: &Obj<ChoscoruiV2AppDelegate>,
    _: Option<&Obj<NSNotification>>,
) {
    push_event(AppEvent::Activated);
}

pub(crate) fn app_did_resign_active(
    _: &Obj<ChoscoruiV2AppDelegate>,
    _: Option<&Obj<NSNotification>>,
) {
    push_event(AppEvent::Deactivated);
}

pub(crate) fn app_quit_chosen(_: &Obj<ChoscoruiV2AppDelegate>, _: Option<&Obj<NSObject>>) {
    push_event(AppEvent::QuitRequested);
}

pub(crate) fn app_quit_event(
    _: &Obj<ChoscoruiV2AppDelegate>,
    _: Option<&Obj<NSAppleEventDescriptor>>,
    _: Option<&Obj<NSAppleEventDescriptor>>,
) {
    push_event(AppEvent::QuitRequested);
}

pub(crate) fn app_should_handle_reopen(
    _: &Obj<ChoscoruiV2AppDelegate>,
    _: Option<&Obj<NSApplication>>,
    visible: Bool,
) -> bool {
    push_event(AppEvent::Reopen {
        has_visible_windows: visible.get(),
    });
    false
}

pub(crate) fn app_open_urls(
    _: &Obj<ChoscoruiV2AppDelegate>,
    _: Option<&Obj<NSApplication>>,
    urls: Option<&Obj<NSArray>>,
) {
    let Some(urls) = urls else {
        return;
    };
    let (files, others) = urls_from_array(urls);
    if !files.is_empty() {
        push_event(AppEvent::OpenFiles(files));
    }
    if !others.is_empty() {
        push_event(AppEvent::OpenUrls(others));
    }
}

struct CompletionHandler<'a>(Option<&'a Block<()>>);

impl Drop for CompletionHandler<'_> {
    fn drop(&mut self) {
        if let Some(handler) = self.0 {
            handler.call();
        }
    }
}

pub(crate) fn notification_did_receive(
    _: &Obj<ChoscoruiV2AppDelegate>,
    _: Option<&Obj<UNUserNotificationCenter>>,
    response: Option<&Obj<UNNotificationResponse>>,
    handler: Option<&Block<()>>,
) {
    let _handler = CompletionHandler(handler);
    let Some(response) = response else {
        return;
    };
    let identifier = RESPONSE_NOTIFICATION
        .send(response, ())
        .and_then(|notification| NOTIFICATION_REQUEST.send(notification, ()))
        .and_then(|request| REQUEST_IDENTIFIER.send(request, ()))
        .and_then(|identifier| string(&identifier))
        .unwrap_or_default();
    let action = RESPONSE_ACTION_IDENTIFIER
        .send(response, ())
        .and_then(|action| string(&action))
        .unwrap_or_default();
    push_event(AppEvent::NotificationActivated { identifier, action });
}

pub(crate) fn notification_will_present(
    _: &Obj<ChoscoruiV2AppDelegate>,
    _: Option<&Obj<UNUserNotificationCenter>>,
    _: Option<&Obj<UNNotification>>,
    handler: Option<&Block<(usize,)>>,
) {
    if let Some(handler) = handler {
        handler.call(PRESENTATION_SOUND | PRESENTATION_LIST | PRESENTATION_BANNER);
    }
}

fn app_delegate() -> Result<&'static Obj<NSObject>, Error> {
    static DELEGATE: OnceLock<Result<ProcessObject<NSObject>, Error>> = OnceLock::new();
    let result = DELEGATE.get_or_init(|| {
        ChoscoruiV2AppDelegate::register()?;
        alloc_init::<ChoscoruiV2AppDelegate>()
            .map(|delegate| ProcessObject::new(delegate.into_super::<NSObject>()))
    });
    match result {
        Ok(delegate) => delegate.get().ok_or(Error::WrongThread),
        Err(error) => Err(*error),
    }
}

pub(super) fn install_app_delegate(application: &Obj<NSApplication>) -> Result<(), Error> {
    let delegate = app_delegate()?;
    let installed = APPLICATION_DELEGATE.send(application, ());
    if installed.is_none_or(|installed| installed.addr() != delegate.addr()) {
        SET_APPLICATION_DELEGATE.send(application, (Some(delegate),));
    }
    Ok(())
}

pub(super) fn handle_quit_events() -> Result<(), Error> {
    let manager = SHARED_APPLE_EVENT_MANAGER
        .class_send(())?
        .ok_or(Error::AppKitUnavailable)?;
    SET_APPLE_EVENT_HANDLER.send(
        manager,
        (
            app_delegate()?,
            QUIT_EVENT.selector(),
            CORE_EVENT_CLASS,
            QUIT_EVENT_ID,
        ),
    );
    Ok(())
}

fn shared_application() -> Result<&'static Obj<NSApplication>, Error> {
    SHARED_APPLICATION
        .class_send(())?
        .ok_or(Error::AppKitUnavailable)
}

impl Application {
    pub fn take_app_events(&self) -> Vec<AppEvent> {
        take_app_events()
    }

    #[doc(hidden)]
    pub fn simulate_open_urls(&self, urls: &[&str]) -> Result<(), DesktopError> {
        let _pool = Pool::new()?;
        let mut values = Vec::new();
        for url in urls {
            values.push(ns_url(url)?);
        }
        let objects: Vec<&Obj<NSObject>> = values.iter().map(|url| url.upcast()).collect();
        let array = ffi::foundation::ns_array(&objects)?;
        let application = shared_application()?;
        let delegate = APPLICATION_DELEGATE
            .send(application, ())
            .ok_or(DesktopError::AppKitUnavailable)?;
        OPEN_URLS.send(delegate, (application, &array));
        Ok(())
    }

    #[doc(hidden)]
    pub fn simulate_reopen(&self, has_visible_windows: bool) -> bool {
        let _pool = Pool::new();
        let Ok(application) = shared_application() else {
            return false;
        };
        APPLICATION_DELEGATE
            .send(application, ())
            .is_some_and(|delegate| {
                SHOULD_HANDLE_REOPEN.send(delegate, (application, has_visible_windows))
            })
    }
}

fn ns_string(value: &str) -> Result<Retained<NSString>, DesktopError> {
    ffi::foundation::ns_string(value).map_err(|error| match error {
        TextError::InteriorNul => DesktopError::InvalidText,
        TextError::Unavailable => DesktopError::AppKitUnavailable,
    })
}

fn ns_url(url: &str) -> Result<Retained<NsUrl>, DesktopError> {
    let text = ns_string(url).map_err(|_| DesktopError::InvalidUrl)?;
    let url = URL_WITH_STRING
        .class_send((&text,))?
        .ok_or(DesktopError::InvalidUrl)?;
    if SCHEME.send(&url, ()).is_none() {
        return Err(DesktopError::InvalidUrl);
    }
    Ok(url)
}

pub fn url_handler(url: &str) -> Result<Option<PathBuf>, DesktopError> {
    let _pool = Pool::new()?;
    let url = ns_url(url)?;
    let workspace = SHARED_WORKSPACE
        .class_send(())?
        .ok_or(DesktopError::AppKitUnavailable)?;
    let Some(app) = URL_FOR_APPLICATION_TO_OPEN_URL.send(workspace, (&url,)) else {
        return Ok(None);
    };
    Ok(PATH
        .send(&app, ())
        .and_then(|path| string(&path))
        .map(PathBuf::from))
}

fn open(url: &Obj<NsUrl>) -> Result<(), DesktopError> {
    let workspace = SHARED_WORKSPACE
        .class_send(())?
        .ok_or(DesktopError::AppKitUnavailable)?;
    let handled = URL_FOR_APPLICATION_TO_OPEN_URL
        .send(workspace, (url,))
        .is_some();
    if handled && WORKSPACE_OPEN_URL.send(workspace, (url,)) {
        Ok(())
    } else {
        Err(DesktopError::NoHandler)
    }
}

fn existing_file_url(path: &Path) -> Result<Retained<NsUrl>, DesktopError> {
    if !path.exists() {
        return Err(DesktopError::NoHandler);
    }
    let path = std::path::absolute(path).map_err(|_| DesktopError::InvalidUrl)?;
    let path = ns_string(path.to_str().ok_or(DesktopError::InvalidText)?)?;
    FILE_URL_WITH_PATH
        .class_send((&path,))?
        .ok_or(DesktopError::InvalidUrl)
}

pub fn open_url(url: &str) -> Result<(), DesktopError> {
    let _pool = Pool::new()?;
    let url = ns_url(url)?;
    open(&url)
}

pub fn open_path(path: &Path) -> Result<(), DesktopError> {
    let _pool = Pool::new()?;
    let url = existing_file_url(path)?;
    open(&url)
}

pub fn reveal_path(path: &Path) -> Result<(), DesktopError> {
    let _pool = Pool::new()?;
    let url = existing_file_url(path)?;
    let urls = ffi::foundation::ns_array(&[url.upcast()])?;
    let workspace = SHARED_WORKSPACE
        .class_send(())?
        .ok_or(DesktopError::AppKitUnavailable)?;
    REVEAL_URLS.send(workspace, (&urls,));
    Ok(())
}

pub struct StatusItem {
    item: Retained<NSStatusItem>,
    menu: Option<ContextMenu>,
    _main_thread: PhantomData<Rc<()>>,
}

impl StatusItem {
    pub fn new(title: &str) -> Result<Self, Error> {
        let _pool = Pool::new()?;
        let bar = SYSTEM_STATUS_BAR
            .class_send(())?
            .ok_or(Error::AppKitUnavailable)?;
        let item = STATUS_ITEM_WITH_LENGTH
            .send(bar, (-1.0,))
            .ok_or(Error::AppKitUnavailable)?;
        let status = Self {
            item,
            menu: None,
            _main_thread: PhantomData,
        };
        status.set_title(title)?;
        Ok(status)
    }

    pub fn set_title(&self, title: &str) -> Result<(), Error> {
        let _pool = Pool::new()?;
        let title = ffi::foundation::ns_string(title)?;
        if let Some(button) = STATUS_ITEM_BUTTON.send(&self.item, ()) {
            SET_BUTTON_TITLE.send(button, (&title,));
        }
        Ok(())
    }

    pub fn title(&self) -> String {
        let _pool = Pool::new();
        STATUS_ITEM_BUTTON
            .send(&self.item, ())
            .and_then(|button| BUTTON_TITLE.send(button, ()))
            .and_then(|title| string(&title))
            .unwrap_or_default()
    }

    pub fn set_tooltip(&self, tooltip: &str) -> Result<(), Error> {
        let _pool = Pool::new()?;
        let tooltip = ffi::foundation::ns_string(tooltip)?;
        if let Some(button) = STATUS_ITEM_BUTTON.send(&self.item, ()) {
            SET_TOOL_TIP.send(button, (Some(&tooltip),));
        }
        Ok(())
    }

    pub fn set_visible(&self, visible: bool) {
        let _pool = Pool::new();
        SET_STATUS_ITEM_VISIBLE.send(&self.item, (visible,));
    }

    pub fn is_visible(&self) -> bool {
        let _pool = Pool::new();
        IS_STATUS_ITEM_VISIBLE.send(&self.item, ())
    }

    pub fn set_menu(&mut self, menu: Option<ContextMenu>) {
        let _pool = Pool::new();
        SET_STATUS_ITEM_MENU.send(&self.item, (menu.as_ref().map(ContextMenu::menu),));
        self.menu = menu;
    }

    pub fn menu(&self) -> Option<&ContextMenu> {
        self.menu.as_ref()
    }
}

impl Drop for StatusItem {
    fn drop(&mut self) {
        SET_STATUS_ITEM_MENU.send(&self.item, (None,));
        if let Ok(Some(bar)) = SYSTEM_STATUS_BAR.class_send(()) {
            REMOVE_STATUS_ITEM.send(bar, (&self.item,));
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NotificationPermission {
    NotRequested,
    Pending,
    Granted,
    Denied,
}

static PERMISSION: AtomicU8 = AtomicU8::new(0);

fn permission_from(value: u8) -> NotificationPermission {
    match value {
        1 => NotificationPermission::Pending,
        2 => NotificationPermission::Granted,
        3 => NotificationPermission::Denied,
        _ => NotificationPermission::NotRequested,
    }
}

pub fn has_bundle_identifier() -> bool {
    let Ok(_pool) = Pool::new() else {
        return false;
    };
    MAIN_BUNDLE
        .class_send(())
        .ok()
        .flatten()
        .is_some_and(|bundle| BUNDLE_IDENTIFIER.send(&bundle, ()).is_some())
}

fn notification_center() -> Result<&'static Obj<UNUserNotificationCenter>, DesktopError> {
    if !has_bundle_identifier() {
        return Err(DesktopError::RequiresAppBundle);
    }
    let center = CURRENT_NOTIFICATION_CENTER
        .class_send(())?
        .ok_or(DesktopError::AppKitUnavailable)?;
    SET_CENTER_DELEGATE.send(center, (Some(app_delegate()?),));
    Ok(center)
}

struct PermissionAnswer;

impl AuthorizationHandler for PermissionAnswer {
    fn finished(granted: bool) {
        PERMISSION.store(if granted { 2 } else { 3 }, Ordering::SeqCst);
    }
}

pub fn request_notification_permission() -> Result<(), DesktopError> {
    static BLOCK: OnceLock<GlobalBlock<AuthorizationArgs>> = OnceLock::new();
    let block = BLOCK.get_or_init(GlobalBlock::authorization::<PermissionAnswer>);
    let _pool = Pool::new()?;
    let center = notification_center()?;
    PERMISSION.store(1, Ordering::SeqCst);
    let options = AUTHORIZATION_BADGE | AUTHORIZATION_SOUND | AUTHORIZATION_ALERT;
    REQUEST_AUTHORIZATION.send(center, (options, block.as_block()));
    Ok(())
}

pub fn notification_permission() -> NotificationPermission {
    permission_from(PERMISSION.load(Ordering::SeqCst))
}

pub fn post_notification(identifier: &str, title: &str, body: &str) -> Result<(), DesktopError> {
    if notification_permission() == NotificationPermission::Denied {
        return Err(DesktopError::PermissionDenied);
    }
    let _pool = Pool::new()?;
    let center = notification_center()?;
    let content = NEW_CONTENT
        .class_send(())?
        .ok_or(DesktopError::AppKitUnavailable)?;
    SET_CONTENT_TITLE.send(&content, (&*ns_string(title)?,));
    SET_CONTENT_BODY.send(&content, (&*ns_string(body)?,));
    let sound = DEFAULT_SOUND.class_send(())?;
    SET_CONTENT_SOUND.send(&content, (sound.as_deref(),));
    let request = REQUEST_WITH_IDENTIFIER
        .class_send((&*ns_string(identifier)?, &content, None))?
        .ok_or(DesktopError::AppKitUnavailable)?;
    ADD_NOTIFICATION_REQUEST.send(center, (&request, None));
    Ok(())
}

pub fn capabilities() -> choscorui_core::BackendCapabilities {
    use choscorui_core::Condition;
    use choscorui_core::Support::{Conditional, Supported, Unsupported};
    let mut capabilities = choscorui_core::BackendCapabilities::none("macos");
    capabilities.multiple_windows = Supported;
    capabilities.native_menus = Supported;
    capabilities.context_menus = Supported;
    capabilities.native_dialogs = Supported;
    capabilities.clipboard = Supported;
    capabilities.drag_and_drop = Supported;
    capabilities.input_methods = Supported;
    capabilities.accessibility = Supported;
    capabilities.status_items = Supported;
    capabilities.notifications = if has_bundle_identifier() {
        Supported
    } else {
        Conditional(Condition::AppBundle)
    };
    capabilities.open_urls = Supported;
    capabilities.system_appearance = Supported;
    capabilities.text_shaping = Supported;
    capabilities.image_codecs = Supported;
    capabilities.gpu_painting = if crate::metal::gpu_painting() {
        Supported
    } else {
        Unsupported
    };
    capabilities.keyboard = choscorui_core::KeyConvention::Mac;
    capabilities
}
