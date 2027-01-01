use super::*;
use crate::ffi::Obj;
use crate::ffi::appkit::{
    APPLICATION_DELEGATE, CORE_EVENT_CLASS, ChoscoruiV2AppDelegate, NSApplication, OPEN_URLS,
    QUIT_EVENT, QUIT_EVENT_ID, REVEAL_URLS, SET_APPLICATION_DELEGATE,
    SET_DEFAULT_APPLICATION_FOR_SCHEME, SHARED_APPLICATION, SHARED_WORKSPACE, SHOULD_HANDLE_REOPEN,
    URL_FOR_APPLICATION_TO_OPEN_URL, WORKSPACE_OPEN_URL,
};
use crate::ffi::encode::Bool;
use crate::ffi::foundation::{
    ABSOLUTE_STRING, BUNDLE_IDENTIFIER, BUNDLE_URL, FILE_URL_WITH_PATH, IS_FILE_URL, MAIN_BUNDLE,
    NSAppleEventDescriptor, NSArray, NSNotification, NSObject, NSString, NsUrl, PATH, SCHEME,
    SET_APPLE_EVENT_HANDLER, SHARED_APPLE_EVENT_MANAGER, TextError, URL_WITH_STRING, array_items,
    string,
};
use crate::ffi::retained::{ProcessObject, Retained, alloc_init};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub enum AppEvent {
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
    StatusClicked {
        identifier: String,
        frame: Rect,
    },
    Sleeping,
    Woke,
    Authenticated {
        granted: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DesktopError {
    InvalidUrl,
    NoHandler,
    RequiresAppBundle,
    PermissionDenied,
    InvalidText,
    Starting,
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
            Self::Starting => f.write_str("the service is not ready yet"),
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

pub(crate) fn push_event(event: AppEvent) {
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

pub(crate) fn app_delegate() -> Result<&'static Obj<NSObject>, Error> {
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

pub(crate) fn shared_application() -> Result<&'static Obj<NSApplication>, Error> {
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

pub(crate) fn ns_string(value: &str) -> Result<Retained<NSString>, DesktopError> {
    ffi::foundation::ns_string(value).map_err(|error| match error {
        TextError::InteriorNul => DesktopError::InvalidText,
        TextError::Unavailable => DesktopError::AppKitUnavailable,
    })
}

pub(crate) fn ns_url(url: &str) -> Result<Retained<NsUrl>, DesktopError> {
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

fn bundle_url() -> Result<Retained<NsUrl>, DesktopError> {
    let bundle = MAIN_BUNDLE
        .class_send(())?
        .filter(|bundle| BUNDLE_IDENTIFIER.send(bundle, ()).is_some())
        .ok_or(DesktopError::RequiresAppBundle)?;
    BUNDLE_URL
        .send(&bundle, ())
        .ok_or(DesktopError::RequiresAppBundle)
}

pub(crate) fn claim_links(scheme: &str) -> Result<(), DesktopError> {
    let _pool = Pool::new()?;
    ns_url(&format!("{scheme}:x"))?;
    let name = ns_string(scheme)?;
    let app = bundle_url()?;
    let workspace = SHARED_WORKSPACE
        .class_send(())?
        .ok_or(DesktopError::AppKitUnavailable)?;
    SET_DEFAULT_APPLICATION_FOR_SCHEME.send(workspace, (&app, &name, None));
    Ok(())
}

pub(crate) fn claims_links(scheme: &str) -> Result<bool, DesktopError> {
    let handler = url_handler(&format!("{scheme}:x"))?;
    let _pool = Pool::new()?;
    let app = PATH
        .send(&*bundle_url()?, ())
        .and_then(|path| string(&path))
        .map(PathBuf::from);
    Ok(handler.is_some() && handler == app)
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

pub(crate) fn existing_file_url(path: &Path) -> Result<Retained<NsUrl>, DesktopError> {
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
    capabilities.app_icon = Supported;
    capabilities.spelling = Supported;
    capabilities.printing = Supported;
    capabilities.alerts = Supported;
    capabilities.trash = Supported;
    capabilities.sharing = Supported;
    capabilities.recent_files = Supported;
    capabilities.power = Supported;
    capabilities.authentication = Supported;
    capabilities.font_files = Supported;
    capabilities.native_views = Supported;
    capabilities.media = Supported;
    capabilities.window_styles = Supported;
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
