use super::block::{AuthorizationBlock, Block};
use super::class::{Obj, objc_class, objc_protocol};
use super::foundation::{NSArray, NSDictionary, NSObject, NSSet, NSString, NsUrl};
use super::msg::{Autoreleased, Shared, messages};
use super::retained::Retained;
use super::sdk::sdk_const;
use crate::Error;

#[link(name = "UserNotifications", kind = "framework")]
unsafe extern "C" {}

objc_class!(UNUserNotificationCenter: NSObject);
objc_class!(UNNotificationContent: NSObject);
objc_class!(UNMutableNotificationContent: UNNotificationContent: NSObject);
objc_class!(UNNotificationSound: NSObject);
objc_class!(UNNotificationTrigger: NSObject);
objc_class!(UNTimeIntervalNotificationTrigger: UNNotificationTrigger: NSObject);
objc_class!(UNNotificationAction: NSObject);
objc_class!(UNTextInputNotificationAction: UNNotificationAction: NSObject);
objc_class!(UNNotificationCategory: NSObject);
objc_class!(UNNotificationAttachment: NSObject);
objc_class!(UNNotificationRequest: NSObject);
objc_class!(UNNotification: NSObject);
objc_class!(UNNotificationResponse: NSObject);
objc_class!(UNTextInputNotificationResponse: UNNotificationResponse: NSObject);
objc_protocol!(UNUserNotificationCenterDelegate);

sdk_const! {
    pub(crate) AUTHORIZATION_BADGE: usize = 1 << 0, sdk = UNAuthorizationOptionBadge;
    pub(crate) AUTHORIZATION_SOUND: usize = 1 << 1, sdk = UNAuthorizationOptionSound;
    pub(crate) AUTHORIZATION_ALERT: usize = 1 << 2, sdk = UNAuthorizationOptionAlert;
    pub(crate) PRESENTATION_SOUND: usize = 1 << 1, sdk = UNNotificationPresentationOptionSound;
    pub(crate) PRESENTATION_LIST: usize = 1 << 3, sdk = UNNotificationPresentationOptionList;
    pub(crate) PRESENTATION_BANNER: usize = 1 << 4,
        sdk = UNNotificationPresentationOptionBanner;
    pub(crate) ACTION_DESTRUCTIVE: usize = 1 << 1, sdk = UNNotificationActionOptionDestructive;
    pub(crate) ACTION_FOREGROUND: usize = 1 << 2, sdk = UNNotificationActionOptionForeground;
    pub(crate) CATEGORY_REPORTS_DISMISSAL: usize = 1,
        sdk = UNNotificationCategoryOptionCustomDismissAction;
}

type ErrorOut = *const Option<&'static Obj<NSObject>>;

messages! {
    pub(crate) CURRENT_NOTIFICATION_CENTER: class UNUserNotificationCenter,
        c"currentNotificationCenter", () -> Shared<UNUserNotificationCenter>;
    pub(crate) SET_CENTER_DELEGATE: instance UNUserNotificationCenter, c"setDelegate:",
        (Option<&Obj<NSObject>>) -> ();
    pub(crate) REQUEST_AUTHORIZATION: instance UNUserNotificationCenter,
        c"requestAuthorizationWithOptions:completionHandler:",
        (usize, &AuthorizationBlock) -> ();
    pub(crate) ADD_NOTIFICATION_REQUEST: instance UNUserNotificationCenter,
        c"addNotificationRequest:withCompletionHandler:",
        (&Obj<UNNotificationRequest>, Option<&Block<(Option<&Obj<NSObject>>,)>>) -> ();
    pub(crate) NEW_CONTENT: class UNMutableNotificationContent, c"new",
        () -> Option<Retained<UNMutableNotificationContent>>;
    pub(crate) SET_CONTENT_TITLE: instance UNMutableNotificationContent, c"setTitle:",
        (&Obj<NSString>) -> ();
    pub(crate) SET_CONTENT_BODY: instance UNMutableNotificationContent, c"setBody:",
        (&Obj<NSString>) -> ();
    pub(crate) SET_CONTENT_SOUND: instance UNMutableNotificationContent, c"setSound:",
        (Option<&Obj<UNNotificationSound>>) -> ();
    pub(crate) DEFAULT_SOUND: class UNNotificationSound, c"defaultSound",
        () -> Autoreleased<UNNotificationSound>;
    pub(crate) REQUEST_WITH_IDENTIFIER: class UNNotificationRequest,
        c"requestWithIdentifier:content:trigger:",
        (&Obj<NSString>, &Obj<UNNotificationContent>, Option<&Obj<UNNotificationTrigger>>)
            -> Autoreleased<UNNotificationRequest>;
    pub(crate) REQUEST_IDENTIFIER: instance UNNotificationRequest, c"identifier",
        () -> Autoreleased<NSString>;
    pub(crate) NOTIFICATION_REQUEST: instance UNNotification, c"request",
        () -> Option<&Obj<UNNotificationRequest>>;
    pub(crate) RESPONSE_NOTIFICATION: instance UNNotificationResponse, c"notification",
        () -> Option<&Obj<UNNotification>>;
    pub(crate) RESPONSE_ACTION_IDENTIFIER: instance UNNotificationResponse,
        c"actionIdentifier", () -> Autoreleased<NSString>;
    pub(crate) SET_CATEGORIES: instance UNUserNotificationCenter, c"setNotificationCategories:",
        (&Obj<NSSet>) -> ();
    pub(crate) REMOVE_PENDING: instance UNUserNotificationCenter,
        c"removePendingNotificationRequestsWithIdentifiers:", (&Obj<NSArray>) -> ();
    pub(crate) REMOVE_DELIVERED: instance UNUserNotificationCenter,
        c"removeDeliveredNotificationsWithIdentifiers:", (&Obj<NSArray>) -> ();
    pub(crate) SET_CONTENT_SUBTITLE: instance UNMutableNotificationContent, c"setSubtitle:",
        (&Obj<NSString>) -> ();
    pub(crate) SET_CONTENT_THREAD: instance UNMutableNotificationContent,
        c"setThreadIdentifier:", (&Obj<NSString>) -> ();
    pub(crate) SET_CONTENT_CATEGORY: instance UNMutableNotificationContent,
        c"setCategoryIdentifier:", (&Obj<NSString>) -> ();
    pub(crate) SET_CONTENT_ATTACHMENTS: instance UNMutableNotificationContent,
        c"setAttachments:", (&Obj<NSArray>) -> ();
    pub(crate) SOUND_NAMED: class UNNotificationSound, c"soundNamed:",
        (&Obj<NSString>) -> Autoreleased<UNNotificationSound>;
    pub(crate) TRIGGER_AFTER: class UNTimeIntervalNotificationTrigger,
        c"triggerWithTimeInterval:repeats:",
        (f64, bool) -> Autoreleased<UNTimeIntervalNotificationTrigger>;
    pub(crate) ACTION: class UNNotificationAction, c"actionWithIdentifier:title:options:",
        (&Obj<NSString>, &Obj<NSString>, usize) -> Autoreleased<UNNotificationAction>;
    pub(crate) TEXT_ACTION: class UNTextInputNotificationAction,
        c"actionWithIdentifier:title:options:textInputButtonTitle:textInputPlaceholder:",
        (&Obj<NSString>, &Obj<NSString>, usize, &Obj<NSString>, &Obj<NSString>)
            -> Autoreleased<UNTextInputNotificationAction>;
    pub(crate) CATEGORY: class UNNotificationCategory,
        c"categoryWithIdentifier:actions:intentIdentifiers:options:",
        (&Obj<NSString>, &Obj<NSArray>, &Obj<NSArray>, usize)
            -> Autoreleased<UNNotificationCategory>;
    ATTACHMENT: class UNNotificationAttachment,
        c"attachmentWithIdentifier:URL:options:error:",
        (&Obj<NSString>, &Obj<NsUrl>, Option<&Obj<NSDictionary>>, ErrorOut)
            -> Autoreleased<UNNotificationAttachment>;
    pub(crate) REPLY_TEXT: instance UNTextInputNotificationResponse, c"userText",
        () -> Autoreleased<NSString>;
}

pub(crate) fn attachment(
    identifier: &Obj<NSString>,
    url: &Obj<NsUrl>,
) -> Result<Option<Retained<UNNotificationAttachment>>, Error> {
    ATTACHMENT.class_send((identifier, url, None, std::ptr::null()))
}
