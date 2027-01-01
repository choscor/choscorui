mod appearance;
mod links;
mod notifications;
mod power;
mod recent;
mod spelling;

use crate::ffi::power::{Request, idle_time, status};
use crate::ffi::printing::choose_printer;
use crate::ffi::shell::{Choice, FileDialog, recycle};
use crate::ffi::system::{is_running, memory_use, processor_time};
use crate::ffi::window::active_window;
use crate::{Application, Error, StatusItems, SystemClipboard, decode_image, printing};
use choscorui_core::{
    AlertRequest, AppFolder, AppInfo, AppUsage, Attention, Awake, BackendCapabilities,
    DesktopEvent, DragFormat, DragItem, FileDialogKind, FileDialogRequest, FontFamily,
    ImageDecoder, KeepAwake, NotificationPermission, PowerState, PrintJob, Screen, Service,
    ServiceBackend, ServiceError, StatusItemSpec, Support, SystemAppearance, SystemNotification,
    Timer, app_folder, launch_events,
};
use notifications::{Events, Notifier, push};
use power::SleepWatch;
use recent::RecentFiles;
use spelling::Speller;
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::ffi::OsString;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

pub type AlertPresenter = Box<dyn Fn(&AlertRequest) -> Result<usize, ServiceError>>;

pub struct ServiceOptions {
    pub app_id: String,
    pub application: Rc<Application>,
    pub capabilities: BackendCapabilities,
    pub alerts: AlertPresenter,
}

pub struct NativeServices {
    events: Events,
    active: Cell<bool>,
    speller: OnceCell<Option<Speller>>,
    notifier: OnceCell<Option<Rc<Notifier>>>,
    later: RefCell<HashMap<String, Timer>>,
    status_items: OnceCell<Option<StatusItems>>,
    clipboard: SystemClipboard,
    _sleep: Option<SleepWatch>,
    options: ServiceOptions,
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
        &mut base.spelling,
        &mut base.notifications,
        &mut base.status_items,
        &mut base.app_icon,
        &mut base.printing,
        &mut base.accessibility,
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

fn printable(job: &PrintJob) -> Result<(), ServiceError> {
    if job.title.contains('\0') {
        return Err(ServiceError::InvalidText);
    }
    Ok(())
}

impl NativeServices {
    pub fn new(options: ServiceOptions) -> Self {
        let events = Events::default();
        Self {
            clipboard: options.application.clipboard(),
            options,
            speller: OnceCell::new(),
            notifier: OnceCell::new(),
            later: RefCell::default(),
            status_items: OnceCell::new(),
            _sleep: SleepWatch::new(&events),
            events,
            active: Cell::new(false),
        }
    }

    pub fn open_launch_arguments(&self, args: impl IntoIterator<Item = OsString>) {
        for event in launch_events(args) {
            push(&self.events, event);
        }
    }

    pub fn set_active(&self, active: bool) {
        if self.active.replace(active) != active {
            let event = if active {
                DesktopEvent::Activated
            } else {
                DesktopEvent::Deactivated
            };
            push(&self.events, event);
        }
    }

    fn speller(&self) -> Result<&Speller, ServiceError> {
        let speller = self.speller.get_or_init(Speller::new);
        let unsupported = ServiceError::Unsupported(Service::Spelling);
        speller.as_ref().ok_or(unsupported)
    }

    fn notifier(&self) -> Result<&Rc<Notifier>, ServiceError> {
        if self.options.app_id.is_empty() {
            return Err(ServiceError::Unsupported(Service::Notifications));
        }
        let open = || {
            let name = self.app_info().name.unwrap_or_default();
            let poster = self.options.application.poster();
            Notifier::new(&self.options.app_id, &name, &self.events, poster).map(Rc::new)
        };
        let notifier = self.notifier.get_or_init(open);
        let failed = ServiceError::Failed(Service::Notifications);
        notifier.as_ref().ok_or(failed)
    }

    fn post_later(
        &self,
        notification: &SystemNotification,
        delay: Duration,
    ) -> Result<(), ServiceError> {
        let (notifier, events) = (Rc::clone(self.notifier()?), Arc::clone(&self.events));
        let waiting = notification.clone();
        let post = move || {
            if let Err(error) = notifier.post(&waiting) {
                let identifier = waiting.identifier;
                let result = Err(error);
                push(
                    &events,
                    DesktopEvent::NotificationPosted { identifier, result },
                );
            }
        };
        let timer = self
            .options
            .application
            .schedule_once(delay, post)
            .map_err(failed(Service::Notifications))?;
        let mut later = self.later.borrow_mut();
        later.retain(|_, timer| timer.is_active());
        later.insert(notification.identifier.clone(), timer);
        Ok(())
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
        self.clipboard.read(formats).map_err(clipboard_error)
    }

    fn set_clipboard(&self, items: &[DragItem]) -> Result<(), ServiceError> {
        self.clipboard.write(items).map_err(clipboard_error)
    }

    fn clipboard_changes(&self) -> Result<u64, ServiceError> {
        Ok(self.clipboard.changes())
    }

    fn screens(&self) -> Vec<Screen> {
        self.options.application.screens()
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

    fn pdf(&self, job: &PrintJob) -> Result<Vec<u8>, ServiceError> {
        printable(job)?;
        let made = self.options.application.work_aside(|| printing::pdf(job));
        made.unwrap_or(Err(ServiceError::Failed(Service::Printing)))
    }

    fn print(&self, job: &PrintJob) -> Result<bool, ServiceError> {
        printable(job)?;
        let paper = (job.size.width, job.size.height);
        let choice = choose_printer(active_window(), job.pages.len(), paper)
            .map_err(failed(Service::Printing))?;
        let Some(choice) = choice else {
            return Ok(false);
        };
        let printed = self
            .options
            .application
            .work_aside(|| printing::print(job, &choice));
        printed.unwrap_or(Err(ServiceError::Failed(Service::Printing)))
    }

    fn take_events(&self) -> Vec<DesktopEvent> {
        let mut events = self
            .events
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        std::mem::take(&mut *events)
    }

    fn misspelled(&self, text: &str) -> Result<Vec<Range<usize>>, ServiceError> {
        let errors = self.speller()?.misspelled(text);
        errors.map_err(failed(Service::Spelling))
    }

    fn spelling_suggestions(&self, word: &str) -> Result<Vec<String>, ServiceError> {
        let suggestions = self.speller()?.suggestions(word);
        suggestions.map_err(failed(Service::Spelling))
    }

    fn learn_spelling(&self, word: &str) -> Result<(), ServiceError> {
        let learned = self.speller()?.learn(word);
        learned.map_err(failed(Service::Spelling))
    }

    fn notification_permission(&self) -> Result<NotificationPermission, ServiceError> {
        Ok(if self.notifier()?.is_blocked() {
            NotificationPermission::Denied
        } else {
            NotificationPermission::Granted
        })
    }

    fn request_notification_permission(&self) -> Result<(), ServiceError> {
        self.notifier().map(drop)
    }

    fn post_notification(&self, notification: &SystemNotification) -> Result<(), ServiceError> {
        self.later.borrow_mut().remove(&notification.identifier);
        match notification.after {
            Some(delay) => self.post_later(notification, delay),
            None => self.notifier()?.post(notification),
        }
    }

    fn remove_notification(&self, identifier: &str) -> Result<(), ServiceError> {
        self.later.borrow_mut().remove(identifier);
        self.notifier()?.remove(identifier)
    }

    fn set_status_items(&self, items: &[StatusItemSpec]) -> Result<(), ServiceError> {
        if items.is_empty() && self.status_items.get().is_none() {
            return Ok(());
        }
        let open = || {
            let events = Arc::clone(&self.events);
            let report = move |event| push(&events, event);
            self.options.application.status_items(report).ok()
        };
        let shown = self.status_items.get_or_init(open);
        let error = ServiceError::Failed(Service::StatusItem);
        let shown = shown.as_ref().ok_or(error)?;
        shown.set(items).map_err(failed(Service::StatusItem))
    }

    fn set_badge(&self, text: Option<&str>) -> Result<(), ServiceError> {
        let shown = self.options.application.set_badge(text);
        shown.map_err(failed(Service::AppIcon))
    }

    fn set_progress(&self, fraction: Option<f64>) -> Result<(), ServiceError> {
        let shown = self.options.application.set_progress(fraction);
        shown.map_err(failed(Service::AppIcon))
    }

    fn request_attention(&self, attention: Attention) -> Result<(), ServiceError> {
        self.options.application.request_attention(attention);
        Ok(())
    }
}
