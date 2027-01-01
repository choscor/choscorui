mod appearance;
mod links;
mod power;
mod recent;

use crate::ffi::power::{Request, idle_time, status};
use crate::ffi::shell::{Choice, FileDialog, recycle};
use crate::ffi::system::{is_running, memory_use, processor_time};
use crate::ffi::window::active_window;
use crate::{Error, SystemClipboard, decode_image};
use choscorui_core::{
    AlertRequest, AppFolder, AppInfo, AppUsage, Awake, BackendCapabilities, DesktopEvent,
    DragFormat, DragItem, FileDialogKind, FileDialogRequest, FontFamily, ImageDecoder, KeepAwake,
    PowerState, Screen, Service, ServiceBackend, ServiceError, Support, SystemAppearance,
    app_folder, launch_events,
};
use power::SleepWatch;
use recent::RecentFiles;
use std::cell::{Cell, RefCell};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

type Screens = Box<dyn Fn() -> Vec<Screen>>;

pub type AlertPresenter = Box<dyn Fn(&AlertRequest) -> Result<usize, ServiceError>>;

pub struct ServiceOptions {
    pub app_id: String,
    pub capabilities: BackendCapabilities,
    pub clipboard: SystemClipboard,
    pub screens: Screens,
    pub alerts: AlertPresenter,
}

pub struct NativeServices {
    options: ServiceOptions,
    events: Rc<RefCell<Vec<DesktopEvent>>>,
    active: Cell<bool>,
    _sleep: Option<SleepWatch>,
}

pub fn capabilities(mut base: BackendCapabilities) -> BackendCapabilities {
    for supported in [
        &mut base.system_appearance,
        &mut base.native_dialogs,
        &mut base.alerts,
        &mut base.open_urls,
        &mut base.trash,
        &mut base.recent_files,
        &mut base.power,
    ] {
        *supported = Support::Supported;
    }
    base.font_files = crate::font_files_support();
    base
}

fn clipboard_error(error: Error) -> ServiceError {
    match error {
        Error::InvalidClipboardText => ServiceError::InvalidText,
        _ => ServiceError::Failed(Service::Clipboard),
    }
}

fn failed<E>(service: Service) -> impl FnOnce(E) -> ServiceError {
    move |_| ServiceError::Failed(service)
}

impl NativeServices {
    pub fn new(options: ServiceOptions) -> Self {
        let events = Rc::default();
        Self {
            options,
            _sleep: SleepWatch::new(&events),
            events,
            active: Cell::new(false),
        }
    }

    pub fn open_launch_arguments(&self, args: impl IntoIterator<Item = OsString>) {
        self.events.borrow_mut().extend(launch_events(args));
    }

    pub fn set_active(&self, active: bool) {
        if self.active.replace(active) != active {
            self.events.borrow_mut().push(if active {
                DesktopEvent::Activated
            } else {
                DesktopEvent::Deactivated
            });
        }
    }

    fn recent(&self) -> Result<RecentFiles, ServiceError> {
        app_folder(AppFolder::Data, &self.options.app_id)
            .map(|folder| RecentFiles::new(&folder))
            .ok_or(ServiceError::Unsupported(Service::RecentFiles))
    }
}

impl ServiceBackend for NativeServices {
    fn capabilities(&self) -> BackendCapabilities {
        self.options.capabilities
    }

    fn image_decoder(&self) -> Option<ImageDecoder> {
        let codecs = self.options.capabilities.image_codecs;
        codecs
            .is_supported()
            .then_some(decode_image as ImageDecoder)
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
        self.options
            .clipboard
            .read(formats)
            .map_err(clipboard_error)
    }

    fn set_clipboard(&self, items: &[DragItem]) -> Result<(), ServiceError> {
        self.options.clipboard.write(items).map_err(clipboard_error)
    }

    fn clipboard_changes(&self) -> Result<u64, ServiceError> {
        Ok(self.options.clipboard.changes())
    }

    fn screens(&self) -> Vec<Screen> {
        (self.options.screens)()
    }

    fn app_usage(&self) -> Option<AppUsage> {
        let (memory, peak_memory) = memory_use()?;
        Some(AppUsage {
            cpu: processor_time()?,
            memory,
            peak_memory,
        })
    }

    fn is_running(&self, process: u32) -> bool {
        is_running(process)
    }

    fn system_appearance(&self) -> Result<SystemAppearance, ServiceError> {
        Ok(appearance::current())
    }

    fn url_handler(&self, url: &str) -> Result<Option<String>, ServiceError> {
        links::handler(url)
    }

    fn claim_links(&self, scheme: &str) -> Result<(), ServiceError> {
        links::claim(scheme)
    }

    fn claims_links(&self, scheme: &str) -> Result<bool, ServiceError> {
        links::claims(scheme)
    }

    fn open_url(&self, url: &str) -> Result<(), ServiceError> {
        links::open_url(url)
    }

    fn open_path(&self, path: &Path) -> Result<(), ServiceError> {
        links::open_path(path)
    }

    fn reveal_path(&self, path: &Path) -> Result<(), ServiceError> {
        links::reveal_path(path)
    }

    fn trash(&self, path: &Path) -> Result<(), ServiceError> {
        let failed = ServiceError::Failed(Service::Trash);
        let path = std::path::absolute(path).map_err(|_| failed.clone())?;
        match recycle(&path) {
            Ok(true) => Ok(()),
            _ => Err(failed),
        }
    }

    fn add_recent_file(&self, path: &Path) -> Result<(), ServiceError> {
        let list = self.recent()?;
        list.add(path).map_err(failed(Service::RecentFiles))
    }

    fn recent_files(&self) -> Result<Vec<PathBuf>, ServiceError> {
        self.recent()?.files().map_err(failed(Service::RecentFiles))
    }

    fn clear_recent_files(&self) -> Result<(), ServiceError> {
        self.recent()?.clear().map_err(failed(Service::RecentFiles))
    }

    fn power(&self) -> Result<PowerState, ServiceError> {
        status()
            .map(|status| power::state(&status))
            .ok_or(ServiceError::Failed(Service::Power))
    }

    fn idle_time(&self) -> Result<Duration, ServiceError> {
        idle_time().ok_or(ServiceError::Failed(Service::Power))
    }

    fn keep_awake(&self, awake: Awake, reason: &str) -> Result<KeepAwake, ServiceError> {
        let request = Request::new(reason, awake == Awake::Display)
            .ok_or(ServiceError::Failed(Service::Power))?;
        Ok(KeepAwake::new(move || drop(request)))
    }

    fn add_font_file(&self, path: &Path) -> Result<Vec<FontFamily>, ServiceError> {
        let families = crate::add_font_file(path);
        Ok(families
            .iter()
            .map(|name| FontFamily::named(name))
            .collect())
    }

    fn alert(&self, request: &AlertRequest) -> Result<usize, ServiceError> {
        (self.options.alerts)(request)
    }

    fn app_info(&self) -> AppInfo {
        let id = &self.options.app_id;
        let program = std::env::current_exe().ok();
        let name = program.as_deref().and_then(Path::file_stem);
        AppInfo {
            name: name.map(|name| name.to_string_lossy().into_owned()),
            identifier: (!id.is_empty()).then(|| id.clone()),
            version: None,
            build: None,
        }
    }

    fn choose_files(&self, request: &FileDialogRequest) -> Result<Vec<PathBuf>, ServiceError> {
        FileDialog {
            choice: match request.kind {
                FileDialogKind::Open => Choice::File,
                FileDialogKind::OpenMany => Choice::Files,
                FileDialogKind::Directory => Choice::Folder,
                FileDialogKind::Save => Choice::Save,
            },
            title: request.title.as_deref(),
            confirm: request.confirm.as_deref(),
            name: request.suggested_name.as_deref(),
            folder: request.folder.as_deref(),
            extensions: &request.allowed_types,
        }
        .run(active_window())
        .map_err(failed(Service::FileDialogs))
    }

    fn take_events(&self) -> Vec<DesktopEvent> {
        self.events.take()
    }
}
