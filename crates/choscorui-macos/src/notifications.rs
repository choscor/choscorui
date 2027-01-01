use crate::desktop::{app_delegate, existing_file_url, ns_string, push_event};
use crate::ffi::Obj;
use crate::ffi::appkit::ChoscoruiV2AppDelegate;
use crate::ffi::block::{AuthorizationArgs, AuthorizationHandler, Block, GlobalBlock};
use crate::ffi::foundation::{NSObject, SET_WITH_ARRAY, ns_array, string};
use crate::ffi::retained::Retained;
use crate::ffi::user_notifications::{
    ACTION, ACTION_DESTRUCTIVE, ACTION_FOREGROUND, ADD_NOTIFICATION_REQUEST, AUTHORIZATION_ALERT,
    AUTHORIZATION_BADGE, AUTHORIZATION_SOUND, CATEGORY, CATEGORY_REPORTS_DISMISSAL,
    CURRENT_NOTIFICATION_CENTER, DEFAULT_SOUND, NEW_CONTENT, NOTIFICATION_REQUEST,
    PRESENTATION_BANNER, PRESENTATION_LIST, PRESENTATION_SOUND, REMOVE_DELIVERED, REMOVE_PENDING,
    REPLY_TEXT, REQUEST_AUTHORIZATION, REQUEST_IDENTIFIER, REQUEST_WITH_IDENTIFIER,
    RESPONSE_ACTION_IDENTIFIER, RESPONSE_NOTIFICATION, SET_CATEGORIES, SET_CENTER_DELEGATE,
    SET_CONTENT_ATTACHMENTS, SET_CONTENT_BODY, SET_CONTENT_CATEGORY, SET_CONTENT_SOUND,
    SET_CONTENT_SUBTITLE, SET_CONTENT_THREAD, SET_CONTENT_TITLE, SOUND_NAMED, TEXT_ACTION,
    TRIGGER_AFTER, UNMutableNotificationContent, UNNotification, UNNotificationAction,
    UNNotificationCategory, UNNotificationResponse, UNTextInputNotificationResponse,
    UNUserNotificationCenter, attachment,
};
use crate::{AppEvent, DesktopError, Pool, has_bundle_identifier};
use choscorui_core::{NotificationAction, NotificationSound, SystemNotification};
use std::cell::RefCell;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

const OPENED: &str = "com.apple.UNNotificationDefaultActionIdentifier";
const DISMISSED: &str = "com.apple.UNNotificationDismissActionIdentifier";

type Category = (Vec<NotificationAction>, Retained<UNNotificationCategory>);

thread_local! {
    static CATEGORIES: RefCell<Vec<Category>> = const { RefCell::new(Vec::new()) };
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

pub fn post_notification(notification: &SystemNotification) -> Result<(), DesktopError> {
    if notification_permission() == NotificationPermission::Denied {
        return Err(DesktopError::PermissionDenied);
    }
    let _pool = Pool::new()?;
    let center = notification_center()?;
    let content = content(notification)?;
    if !notification.actions.is_empty() {
        let category = category(center, &notification.actions)?;
        SET_CONTENT_CATEGORY.send(&content, (&*ns_string(&category)?,));
    }
    let trigger = match notification.after {
        Some(delay) if !delay.is_zero() => {
            TRIGGER_AFTER.class_send((delay.as_secs_f64(), false))?
        }
        _ => None,
    };
    let request = REQUEST_WITH_IDENTIFIER
        .class_send((
            &*ns_string(&notification.identifier)?,
            content.upcast(),
            trigger.as_deref().map(|trigger| trigger.upcast()),
        ))?
        .ok_or(DesktopError::AppKitUnavailable)?;
    ADD_NOTIFICATION_REQUEST.send(center, (&request, None));
    Ok(())
}

fn content(
    notification: &SystemNotification,
) -> Result<Retained<UNMutableNotificationContent>, DesktopError> {
    let content = NEW_CONTENT
        .class_send(())?
        .ok_or(DesktopError::AppKitUnavailable)?;
    SET_CONTENT_TITLE.send(&content, (&*ns_string(&notification.title)?,));
    SET_CONTENT_BODY.send(&content, (&*ns_string(&notification.body)?,));
    if let Some(subtitle) = &notification.subtitle {
        SET_CONTENT_SUBTITLE.send(&content, (&*ns_string(subtitle)?,));
    }
    if let Some(group) = &notification.group {
        SET_CONTENT_THREAD.send(&content, (&*ns_string(group)?,));
    }
    let sound = match &notification.sound {
        NotificationSound::Default => DEFAULT_SOUND.class_send(())?,
        NotificationSound::Silent => None,
        NotificationSound::Named(name) => SOUND_NAMED.class_send((&*ns_string(name)?,))?,
    };
    SET_CONTENT_SOUND.send(&content, (sound.as_deref(),));
    if let Some(path) = &notification.image {
        let image = attachment(&*ns_string("image")?, &*existing_file_url(path)?)?
            .ok_or(DesktopError::NoHandler)?;
        SET_CONTENT_ATTACHMENTS.send(&content, (&*ns_array(&[image.upcast()])?,));
    }
    Ok(content)
}

fn category(
    center: &Obj<UNUserNotificationCenter>,
    actions: &[NotificationAction],
) -> Result<String, DesktopError> {
    CATEGORIES.with(|known| {
        let mut known = known.borrow_mut();
        let name = |index: usize| format!("choscorui.{index}");
        if let Some(index) = known.iter().position(|(other, _)| other == actions) {
            return Ok(name(index));
        }
        let name = name(known.len());
        let natives = actions.iter().map(native_action);
        let natives = natives.collect::<Result<Vec<_>, _>>()?;
        let natives: Vec<&Obj<NSObject>> = natives.iter().map(|action| action.upcast()).collect();
        let native = CATEGORY
            .class_send((
                &*ns_string(&name)?,
                &*ns_array(&natives)?,
                &*ns_array(&[])?,
                CATEGORY_REPORTS_DISMISSAL,
            ))?
            .ok_or(DesktopError::AppKitUnavailable)?;
        known.push((actions.to_vec(), native));
        let all: Vec<&Obj<NSObject>> = known.iter().map(|(_, native)| native.upcast()).collect();
        let all = SET_WITH_ARRAY
            .class_send((&*ns_array(&all)?,))?
            .ok_or(DesktopError::AppKitUnavailable)?;
        SET_CATEGORIES.send(center, (&all,));
        Ok(name)
    })
}

fn native_action(
    action: &NotificationAction,
) -> Result<Retained<UNNotificationAction>, DesktopError> {
    let (id, title) = (ns_string(&action.id)?, ns_string(&action.title)?);
    let destructive = if action.destructive {
        ACTION_DESTRUCTIVE
    } else {
        0
    };
    let foreground = if action.opens_app {
        ACTION_FOREGROUND
    } else {
        0
    };
    let options = destructive | foreground;
    let native = match &action.reply {
        Some(placeholder) => TEXT_ACTION
            .class_send((&id, &title, options, &title, &*ns_string(placeholder)?))?
            .map(Retained::into_super),
        None => ACTION.class_send((&id, &title, options))?,
    };
    native.ok_or(DesktopError::AppKitUnavailable)
}

pub fn remove_notification(identifier: &str) -> Result<(), DesktopError> {
    let _pool = Pool::new()?;
    let center = notification_center()?;
    let identifiers = ns_array(&[ns_string(identifier)?.upcast()])?;
    REMOVE_PENDING.send(center, (&identifiers,));
    REMOVE_DELIVERED.send(center, (&identifiers,));
    Ok(())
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
    let action = match action.as_str() {
        OPENED => SystemNotification::OPENED.to_owned(),
        DISMISSED => SystemNotification::DISMISSED.to_owned(),
        _ => action,
    };
    let reply = response
        .downcast::<UNTextInputNotificationResponse>()
        .and_then(|response| REPLY_TEXT.send(response, ()))
        .and_then(|text| string(&text));
    push_event(AppEvent::NotificationActivated {
        identifier,
        action,
        reply,
    });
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
