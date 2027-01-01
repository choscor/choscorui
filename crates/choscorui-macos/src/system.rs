use crate::desktop::{
    app_delegate, existing_file_url, ns_string, ns_url, push_event, shared_application,
};
use crate::ffi::Obj;
use crate::ffi::appkit::{CONTENT_VIEW, ChoscoruiV2AppDelegate, SHARED_WORKSPACE};
use crate::ffi::appkit::{SLEEPING, WOKE};
use crate::ffi::block::{AuthorizationArgs, AuthorizationHandler, GlobalBlock};
use crate::ffi::foundation::{
    BUNDLE_IDENTIFIER, MAIN_BUNDLE, NSNotification, NSObject, NSString, NsUrl, PATH, array_items,
    ns_array, string,
};
use crate::ffi::geometry::{NSPoint, NSRect, NSSize};
use crate::ffi::retained::{Retained, alloc, alloc_init};
use crate::ffi::system::{
    ACCENT_COLOR, ADD_OBSERVER, BEGIN_ACTIVITY, BELOW_IN_FLIPPED_VIEW, BLUE, CLEAR_RECENT,
    CONVERT_COLOR, DOCUMENT_CONTROLLER, END_ACTIVITY, EVALUATE, GREEN, INFO_VALUE,
    KEEP_DISPLAY_AWAKE, KEEP_SYSTEM_AWAKE, KEY_WINDOW, LAContext, LOW_POWER, NOTE_RECENT,
    NSDocumentController, NSProcessInfo, NSSharingServicePicker, NSWorkspaceDidWakeNotification,
    NSWorkspaceWillSleepNotification, OWNER_AUTHENTICATION, PROCESS_INFO, RECENT_URLS, RED,
    SHARE_PICKER, SHOW_SHARE_PICKER, SRGB_SPACE, WORKSPACE_NOTIFICATIONS, battery,
    can_authenticate, seconds_since_input, trash_item,
};
use crate::{AppEvent, DesktopError, Error, Pool, decode_image, imaging};
use choscorui_core::{AppInfo, Awake, Color, DragItem, KeepAwake, PowerState, Rect};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

thread_local! {
    static PICKER: RefCell<Option<Retained<NSSharingServicePicker>>> = const { RefCell::new(None) };
    static OWNER_CHECK: RefCell<Option<Retained<LAContext>>> = const { RefCell::new(None) };
}

pub fn move_to_trash(path: &Path) -> Result<(), DesktopError> {
    let _pool = Pool::new()?;
    if trash_item(&*existing_file_url(path)?)? {
        Ok(())
    } else {
        Err(DesktopError::PermissionDenied)
    }
}

fn document_controller() -> Result<&'static Obj<NSDocumentController>, DesktopError> {
    shared_application()?;
    DOCUMENT_CONTROLLER
        .class_send(())?
        .ok_or(DesktopError::AppKitUnavailable)
}

pub fn add_recent_file(path: &Path) -> Result<(), DesktopError> {
    let _pool = Pool::new()?;
    NOTE_RECENT.send(document_controller()?, (&*existing_file_url(path)?,));
    Ok(())
}

pub fn recent_files() -> Result<Vec<PathBuf>, DesktopError> {
    let _pool = Pool::new()?;
    let urls = RECENT_URLS.send(document_controller()?, ());
    Ok(urls.map_or_else(Vec::new, |urls| {
        array_items(&urls)
            .filter_map(|url| url.downcast::<NsUrl>())
            .filter_map(|url| PATH.send(url, ()))
            .filter_map(|path| string(&path))
            .map(PathBuf::from)
            .collect()
    }))
}

pub fn clear_recent_files() -> Result<(), DesktopError> {
    let _pool = Pool::new()?;
    CLEAR_RECENT.send(document_controller()?, (None,));
    Ok(())
}

fn shared_objects(items: &[DragItem]) -> Result<Vec<Retained<NSObject>>, DesktopError> {
    let mut objects = Vec::new();
    for item in items {
        match item {
            DragItem::Text(text) | DragItem::Html(text) => {
                objects.push(ns_string(text)?.into_super());
            }
            DragItem::Url(url) => objects.push(ns_url(url)?.into_super()),
            DragItem::Files(paths) => {
                for path in paths {
                    objects.push(existing_file_url(path)?.into_super());
                }
            }
            DragItem::Image(bytes) => {
                let image = decode_image(bytes)
                    .ok()
                    .and_then(|image| imaging::ns_image(&image))
                    .ok_or(DesktopError::AppKitUnavailable)?;
                objects.push(image.into_super());
            }
            DragItem::Custom { .. } => {}
        }
    }
    Ok(objects)
}

pub fn share(items: &[DragItem], from: Rect) -> Result<(), DesktopError> {
    let _pool = Pool::new()?;
    let objects = shared_objects(items)?;
    let objects: Vec<&Obj<NSObject>> = objects.iter().map(|object| &**object).collect();
    let view = KEY_WINDOW
        .send(shared_application()?, ())
        .and_then(|window| CONTENT_VIEW.send(window, ()))
        .filter(|_| !objects.is_empty())
        .ok_or(DesktopError::NoHandler)?;
    let picker = SHARE_PICKER
        .init(alloc::<NSSharingServicePicker>()?, (&*ns_array(&objects)?,))
        .ok_or(DesktopError::AppKitUnavailable)?;
    let area = NSRect {
        origin: NSPoint {
            x: from.min_x(),
            y: from.min_y(),
        },
        size: NSSize {
            width: from.size.width,
            height: from.size.height,
        },
    };
    SHOW_SHARE_PICKER.send(&picker, (area, view, BELOW_IN_FLIPPED_VIEW));
    PICKER.set(Some(picker));
    Ok(())
}

fn process_info() -> Result<&'static Obj<NSProcessInfo>, Error> {
    PROCESS_INFO.class_send(())?.ok_or(Error::AppKitUnavailable)
}

pub fn power_state() -> Result<PowerState, DesktopError> {
    let _pool = Pool::new()?;
    let battery = battery();
    Ok(PowerState {
        on_battery: battery.in_use,
        charge: battery.charge,
        charging: battery.charging,
        low_power: LOW_POWER.send(process_info()?, ()),
    })
}

pub fn idle_time() -> Duration {
    Duration::try_from_secs_f64(seconds_since_input()).unwrap_or_default()
}

pub fn keep_awake(awake: Awake, reason: &str) -> Result<KeepAwake, DesktopError> {
    let _pool = Pool::new()?;
    let options = match awake {
        Awake::System => KEEP_SYSTEM_AWAKE,
        Awake::Display => KEEP_SYSTEM_AWAKE | KEEP_DISPLAY_AWAKE,
    };
    let activity = BEGIN_ACTIVITY
        .send(process_info()?, (options, &*ns_string(reason)?))
        .ok_or(DesktopError::AppKitUnavailable)?;
    Ok(KeepAwake::new(move || {
        if let Ok(info) = process_info() {
            END_ACTIVITY.send(info, (&activity,));
        }
    }))
}

struct OwnerAnswer;

impl AuthorizationHandler for OwnerAnswer {
    fn finished(granted: bool) {
        push_event(AppEvent::Authenticated { granted });
    }
}

pub fn authenticate(reason: &str) -> Result<(), DesktopError> {
    static BLOCK: OnceLock<GlobalBlock<AuthorizationArgs>> = OnceLock::new();
    let block = BLOCK.get_or_init(GlobalBlock::authorization::<OwnerAnswer>);
    let _pool = Pool::new()?;
    let context = alloc_init::<LAContext>()?;
    if reason.is_empty() {
        return Err(DesktopError::InvalidText);
    }
    if !can_authenticate(&context) {
        return Err(DesktopError::NoHandler);
    }
    EVALUATE.send(
        &context,
        (OWNER_AUTHENTICATION, &*ns_string(reason)?, block.as_block()),
    );
    OWNER_CHECK.set(Some(context));
    Ok(())
}

pub fn app_info() -> AppInfo {
    let Ok(_pool) = Pool::new() else {
        return AppInfo::default();
    };
    let Ok(Some(bundle)) = MAIN_BUNDLE.class_send(()) else {
        return AppInfo::default();
    };
    let value = |key: &str| {
        let value = INFO_VALUE.send(&bundle, (&*ns_string(key).ok()?,))?;
        string(value.downcast::<NSString>()?)
    };
    AppInfo {
        name: value("CFBundleDisplayName").or_else(|| value("CFBundleName")),
        identifier: BUNDLE_IDENTIFIER
            .send(&bundle, ())
            .and_then(|identifier| string(&identifier)),
        version: value("CFBundleShortVersionString"),
        build: value("CFBundleVersion"),
    }
}

pub fn system_accent() -> Option<Color> {
    let _pool = Pool::new().ok()?;
    let space = SRGB_SPACE.class_send(()).ok()??;
    let accent = ACCENT_COLOR.class_send(()).ok()??;
    let accent = CONVERT_COLOR.send(&accent, (&space,))?;
    let channel = |value: f64| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    Some(Color::rgb8(
        channel(RED.send(&accent, ())),
        channel(GREEN.send(&accent, ())),
        channel(BLUE.send(&accent, ())),
    ))
}

pub(crate) fn sleeping(_: &Obj<ChoscoruiV2AppDelegate>, _: Option<&Obj<NSNotification>>) {
    push_event(AppEvent::Sleeping);
}

pub(crate) fn woke(_: &Obj<ChoscoruiV2AppDelegate>, _: Option<&Obj<NSNotification>>) {
    push_event(AppEvent::Woke);
}

pub(crate) fn watch_sleep() -> Result<(), Error> {
    let center = SHARED_WORKSPACE
        .class_send(())?
        .and_then(|workspace| WORKSPACE_NOTIFICATIONS.send(workspace, ()))
        .ok_or(Error::AppKitUnavailable)?;
    let delegate = app_delegate()?;
    for (selector, name) in [
        (SLEEPING.selector(), NSWorkspaceWillSleepNotification),
        (WOKE.selector(), NSWorkspaceDidWakeNotification),
    ] {
        ADD_OBSERVER.send(center, (delegate, selector, Some(name), None));
    }
    Ok(())
}
