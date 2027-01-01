use crate::{
    AlertResponse, AlertSpec, AppEvent, Clipboard, ContextMenu, DesktopError, Error,
    FileDialogSpec, StatusItem,
};
use choscorui_core::{
    AlertRequest, AppInfo, AppUsage, Attention, Awake, BackendCapabilities, ColorScheme, Condition,
    DesktopEvent, DragFormat, DragItem, FileDialogKind, FileDialogRequest, FontFamily, KeepAwake,
    MediaPlayer, MediaSource, MenuSpec, NotificationPermission, Point, PowerState, PrintJob, Rect,
    Screen, Service, ServiceBackend, ServiceError, StatusItemSpec, SystemAppearance,
    SystemNotification,
};
use std::cell::RefCell;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

#[derive(Default)]
pub struct NativeServices {
    status_items: RefCell<Vec<(String, StatusItem)>>,
}

fn failed(service: Service) -> impl Fn(Error) -> ServiceError {
    move |error| match error {
        Error::InvalidTitle | Error::InvalidClipboardText => ServiceError::InvalidText,
        _ => ServiceError::Failed(service),
    }
}

fn desktop(service: Service) -> impl Fn(DesktopError) -> ServiceError {
    move |error| match error {
        DesktopError::InvalidUrl => ServiceError::InvalidUrl,
        DesktopError::RequiresAppBundle => ServiceError::Unavailable {
            service,
            condition: Condition::AppBundle,
        },
        DesktopError::Starting => ServiceError::Unavailable {
            service,
            condition: Condition::Starting,
        },
        DesktopError::PermissionDenied => ServiceError::PermissionDenied,
        DesktopError::InvalidText => ServiceError::InvalidText,
        DesktopError::NoHandler => ServiceError::NoHandler,
        DesktopError::AppKitUnavailable => ServiceError::Failed(service),
    }
}

fn update_status_item(item: &mut StatusItem, spec: &StatusItemSpec) -> Result<(), ServiceError> {
    let failed = failed(Service::StatusItem);
    item.set_title(&spec.title).map_err(&failed)?;
    item.set_identifier(&spec.identifier).map_err(&failed)?;
    item.set_tooltip(spec.tooltip.as_deref().unwrap_or(""))
        .map_err(&failed)?;
    item.set_image(spec.image.as_ref(), spec.template)
        .map_err(&failed)?;
    if item.menu().map(ContextMenu::spec) != spec.menu.as_ref() {
        let menu = spec.menu.clone().map(ContextMenu::new).transpose();
        item.set_menu(menu.map_err(|_| ServiceError::Failed(Service::StatusItem))?);
    }
    Ok(())
}

impl ServiceBackend for NativeServices {
    fn capabilities(&self) -> BackendCapabilities {
        crate::capabilities()
    }

    fn clipboard_text(&self) -> Result<Option<String>, ServiceError> {
        let clipboard = Clipboard::general().map_err(failed(Service::Clipboard))?;
        clipboard.read_text().map_err(failed(Service::Clipboard))
    }

    fn set_clipboard_text(&self, text: &str) -> Result<(), ServiceError> {
        let clipboard = Clipboard::general().map_err(failed(Service::Clipboard))?;
        clipboard
            .write_text(text)
            .map_err(failed(Service::Clipboard))
    }

    fn clipboard(&self, formats: &[DragFormat]) -> Result<Vec<DragItem>, ServiceError> {
        Clipboard::general()
            .and_then(|clipboard| clipboard.read(formats))
            .map_err(failed(Service::Clipboard))
    }

    fn set_clipboard(&self, items: &[DragItem]) -> Result<(), ServiceError> {
        Clipboard::general()
            .and_then(|clipboard| clipboard.write(items))
            .map_err(failed(Service::Clipboard))
    }

    fn clipboard_changes(&self) -> Result<u64, ServiceError> {
        Clipboard::general()
            .map(|clipboard| clipboard.changes())
            .map_err(failed(Service::Clipboard))
    }

    fn trash(&self, path: &Path) -> Result<(), ServiceError> {
        crate::move_to_trash(path).map_err(desktop(Service::Trash))
    }

    fn add_font_file(&self, path: &Path) -> Result<Vec<FontFamily>, ServiceError> {
        crate::add_font_file(path).map_err(desktop(Service::FontFiles))
    }

    fn share(&self, items: &[DragItem], from: Rect) -> Result<(), ServiceError> {
        crate::share(items, from).map_err(desktop(Service::Sharing))
    }

    fn add_recent_file(&self, path: &Path) -> Result<(), ServiceError> {
        crate::add_recent_file(path).map_err(desktop(Service::RecentFiles))
    }

    fn recent_files(&self) -> Result<Vec<PathBuf>, ServiceError> {
        crate::recent_files().map_err(desktop(Service::RecentFiles))
    }

    fn clear_recent_files(&self) -> Result<(), ServiceError> {
        crate::clear_recent_files().map_err(desktop(Service::RecentFiles))
    }

    fn power(&self) -> Result<PowerState, ServiceError> {
        crate::power_state().map_err(desktop(Service::Power))
    }

    fn idle_time(&self) -> Result<Duration, ServiceError> {
        Ok(crate::idle_time())
    }

    fn keep_awake(&self, awake: Awake, reason: &str) -> Result<KeepAwake, ServiceError> {
        crate::keep_awake(awake, reason).map_err(desktop(Service::Power))
    }

    fn authenticate(&self, reason: &str) -> Result<(), ServiceError> {
        crate::authenticate(reason).map_err(desktop(Service::Authentication))
    }

    fn alert(&self, request: &AlertRequest) -> Result<usize, ServiceError> {
        let spec = AlertSpec::try_from(request).map_err(|_| ServiceError::InvalidText)?;
        match crate::dialog::show_alert(&spec) {
            Ok(AlertResponse::Button(index)) => Ok(index),
            _ => Err(ServiceError::Failed(Service::Alerts)),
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
        crate::process::is_running(process)
    }

    fn app_info(&self) -> AppInfo {
        crate::app_info()
    }

    fn notification_permission(&self) -> Result<NotificationPermission, ServiceError> {
        Ok(match crate::notification_permission() {
            crate::NotificationPermission::NotRequested => NotificationPermission::NotRequested,
            crate::NotificationPermission::Pending => NotificationPermission::Pending,
            crate::NotificationPermission::Granted => NotificationPermission::Granted,
            crate::NotificationPermission::Denied => NotificationPermission::Denied,
        })
    }

    fn request_notification_permission(&self) -> Result<(), ServiceError> {
        crate::request_notification_permission().map_err(desktop(Service::Notifications))
    }

    fn post_notification(&self, notification: &SystemNotification) -> Result<(), ServiceError> {
        crate::post_notification(notification).map_err(desktop(Service::Notifications))
    }

    fn remove_notification(&self, identifier: &str) -> Result<(), ServiceError> {
        crate::remove_notification(identifier).map_err(desktop(Service::Notifications))
    }

    fn set_badge(&self, text: Option<&str>) -> Result<(), ServiceError> {
        crate::set_badge(text).map_err(desktop(Service::AppIcon))
    }

    fn set_progress(&self, fraction: Option<f64>) -> Result<(), ServiceError> {
        crate::set_progress(fraction).map_err(desktop(Service::AppIcon))
    }

    fn request_attention(&self, attention: Attention) -> Result<(), ServiceError> {
        crate::request_attention(attention).map_err(desktop(Service::AppIcon))
    }

    fn set_dock_menu(&self, menu: Option<&MenuSpec>) -> Result<(), ServiceError> {
        let menu = menu.cloned().map(ContextMenu::new).transpose();
        let menu = menu.map_err(|_| ServiceError::Failed(Service::AppIcon))?;
        crate::set_dock_menu(menu).map_err(failed(Service::AppIcon))
    }

    fn set_dock_visible(&self, visible: bool) -> Result<(), ServiceError> {
        crate::set_dock_visible(visible).map_err(desktop(Service::AppIcon))
    }

    fn misspelled(&self, text: &str) -> Result<Vec<Range<usize>>, ServiceError> {
        crate::misspelled(text).map_err(desktop(Service::Spelling))
    }

    fn spelling_suggestions(&self, word: &str) -> Result<Vec<String>, ServiceError> {
        crate::spelling_suggestions(word).map_err(desktop(Service::Spelling))
    }

    fn learn_spelling(&self, word: &str) -> Result<(), ServiceError> {
        crate::learn_spelling(word).map_err(desktop(Service::Spelling))
    }

    fn pdf(&self, job: &PrintJob) -> Result<Vec<u8>, ServiceError> {
        crate::pdf(job).map_err(desktop(Service::Printing))
    }

    fn print(&self, job: &PrintJob) -> Result<bool, ServiceError> {
        crate::print(job).map_err(desktop(Service::Printing))
    }

    fn media_player(&self, source: &MediaSource) -> Result<Rc<dyn MediaPlayer>, ServiceError> {
        crate::media_player(source).map_err(desktop(Service::Media))
    }

    fn screens(&self) -> Vec<Screen> {
        crate::screens()
    }

    fn pointer_position(&self) -> Option<Point> {
        crate::pointer_position()
    }

    fn url_handler(&self, url: &str) -> Result<Option<String>, ServiceError> {
        let handler = crate::url_handler(url).map_err(desktop(Service::OpenUrls))?;
        Ok(handler.map(|path| {
            path.file_stem().map_or_else(
                || path.display().to_string(),
                |stem| stem.to_string_lossy().into_owned(),
            )
        }))
    }

    fn claim_links(&self, scheme: &str) -> Result<(), ServiceError> {
        crate::desktop::claim_links(scheme).map_err(desktop(Service::OpenUrls))
    }

    fn claims_links(&self, scheme: &str) -> Result<bool, ServiceError> {
        crate::desktop::claims_links(scheme).map_err(desktop(Service::OpenUrls))
    }

    fn open_url(&self, url: &str) -> Result<(), ServiceError> {
        crate::open_url(url).map_err(desktop(Service::OpenUrls))
    }

    fn open_path(&self, path: &Path) -> Result<(), ServiceError> {
        crate::open_path(path).map_err(desktop(Service::OpenUrls))
    }

    fn reveal_path(&self, path: &Path) -> Result<(), ServiceError> {
        crate::reveal_path(path).map_err(desktop(Service::OpenUrls))
    }

    fn system_appearance(&self) -> Result<SystemAppearance, ServiceError> {
        let failed = failed(Service::SystemAppearance);
        Ok(SystemAppearance {
            scheme: if crate::system_prefers_dark().map_err(&failed)? {
                ColorScheme::Dark
            } else {
                ColorScheme::Light
            },
            accessibility: crate::system_accessibility_preferences().map_err(&failed)?,
            accent: crate::system_accent(),
        })
    }

    fn set_status_items(&self, items: &[StatusItemSpec]) -> Result<(), ServiceError> {
        let mut shown = self.status_items.borrow_mut();
        shown.retain(|(name, _)| items.iter().any(|item| item.identifier == *name));
        for spec in items {
            let index = match shown.iter().position(|(name, _)| *name == spec.identifier) {
                Some(index) => index,
                None => {
                    let item = StatusItem::new(&spec.title).map_err(failed(Service::StatusItem))?;
                    shown.push((spec.identifier.clone(), item));
                    shown.len() - 1
                }
            };
            update_status_item(&mut shown[index].1, spec)?;
        }
        Ok(())
    }

    fn image_decoder(&self) -> Option<choscorui_core::ImageDecoder> {
        Some(crate::decode_image)
    }

    fn take_events(&self) -> Vec<DesktopEvent> {
        let mut events: Vec<DesktopEvent> = crate::desktop::take_app_events()
            .into_iter()
            .map(|event| match event {
                AppEvent::Activated => DesktopEvent::Activated,
                AppEvent::Deactivated => DesktopEvent::Deactivated,
                AppEvent::QuitRequested => DesktopEvent::QuitRequested,
                AppEvent::Reopen {
                    has_visible_windows,
                } => DesktopEvent::Reopen {
                    has_visible_windows,
                },
                AppEvent::OpenFiles(files) => DesktopEvent::OpenFiles(files),
                AppEvent::OpenUrls(urls) => DesktopEvent::OpenUrls(urls),
                AppEvent::NotificationActivated {
                    identifier,
                    action,
                    reply,
                } => DesktopEvent::NotificationActivated {
                    identifier,
                    action,
                    reply,
                },
                AppEvent::StatusClicked { identifier, frame } => {
                    DesktopEvent::StatusClicked { identifier, frame }
                }
                AppEvent::Sleeping => DesktopEvent::Sleeping,
                AppEvent::Woke => DesktopEvent::Woke,
                AppEvent::Authenticated { granted } => DesktopEvent::Authenticated { granted },
            })
            .collect();
        for (_, item) in self.status_items.borrow().iter() {
            let chosen = item.menu().map(ContextMenu::take_activations);
            events.extend(chosen.into_iter().flatten().map(DesktopEvent::StatusMenu));
        }
        let chosen = crate::dock::take_menu_choices();
        events.extend(chosen.into_iter().map(DesktopEvent::DockMenu));
        events
    }

    fn choose_files(&self, request: &FileDialogRequest) -> Result<Vec<PathBuf>, ServiceError> {
        let invalid = |_| ServiceError::InvalidText;
        let mut spec = match request.kind {
            FileDialogKind::Open => FileDialogSpec::open_file(),
            FileDialogKind::OpenMany => FileDialogSpec::open_files(),
            FileDialogKind::Directory => FileDialogSpec::select_directory(),
            FileDialogKind::Save => FileDialogSpec::save_file(),
        };
        if let Some(title) = &request.title {
            spec = spec.with_title(title.clone()).map_err(invalid)?;
        }
        if let Some(label) = &request.confirm {
            spec = spec.with_prompt(label.clone()).map_err(invalid)?;
        }
        if let Some(folder) = &request.folder {
            spec = spec.with_initial_directory(folder);
        }
        if let Some(name) = &request.suggested_name {
            spec = spec.with_suggested_name(name.clone()).map_err(invalid)?;
        }
        if !request.allowed_types.is_empty() {
            spec = spec
                .with_allowed_extensions(request.allowed_types.iter().cloned())
                .map_err(invalid)?;
        }
        let response = crate::dialog::show_file_dialog(&spec)
            .map_err(|_| ServiceError::Failed(Service::FileDialogs))?;
        Ok(response.paths().to_vec())
    }
}
