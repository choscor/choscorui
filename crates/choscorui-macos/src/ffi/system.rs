use super::appkit::{NSApplication, NSPasteboard, NSView, NSWindow, NSWorkspace};
use super::block::AuthorizationBlock;
use super::cf::{CFArray, CFDictionary, CFString, CFType, CfRetained};
use super::class::{Obj, Sel, objc_class};
use super::foundation::{NSArray, NSBundle, NSObject, NSString, NsUrl};
use super::geometry::NSRect;
use super::msg::{Autoreleased, Init, Shared, messages};
use super::sdk::{c_functions, sdk_const};
use super::window::NSColor;
use crate::Error;
use std::ptr::NonNull;

#[link(name = "LocalAuthentication", kind = "framework")]
unsafe extern "C" {}

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {}

objc_class!(NSFileManager: NSObject);
objc_class!(NSDocumentController: NSObject);
objc_class!(NSSharingServicePicker: NSObject);
objc_class!(NSProcessInfo: NSObject);
objc_class!(NSNotificationCenter: NSObject);
objc_class!(NSColorSpace: NSObject);
objc_class!(LAContext: NSObject);

sdk_const! {
    pub(crate) BELOW_IN_FLIPPED_VIEW: usize = 3, sdk = NSMaxYEdge;
    pub(crate) KEEP_SYSTEM_AWAKE: usize = 1 << 20, sdk = NSActivityIdleSystemSleepDisabled;
    pub(crate) KEEP_DISPLAY_AWAKE: usize = 1 << 40, sdk = NSActivityIdleDisplaySleepDisabled;
    pub(crate) OWNER_AUTHENTICATION: isize = 2, sdk = LAPolicyDeviceOwnerAuthentication;
    SESSION_STATE: i32 = 0, sdk = kCGEventSourceStateCombinedSessionState;
    ANY_INPUT: u32 = u32::MAX, sdk = kCGAnyInputEventType;
}

type ObjectOut = *const Option<&'static Obj<NSObject>>;

messages! {
    pub(crate) CHANGE_COUNT: instance NSPasteboard, c"changeCount", () -> isize;
    pub(crate) KEY_WINDOW: instance NSApplication, c"keyWindow", () -> Option<&Obj<NSWindow>>;

    FILE_MANAGER: class NSFileManager, c"defaultManager", () -> Shared<NSFileManager>;
    TRASH_ITEM: instance NSFileManager, c"trashItemAtURL:resultingItemURL:error:",
        (&Obj<NsUrl>, ObjectOut, ObjectOut) -> bool;

    pub(crate) DOCUMENT_CONTROLLER: class NSDocumentController, c"sharedDocumentController",
        () -> Shared<NSDocumentController>;
    pub(crate) NOTE_RECENT: instance NSDocumentController, c"noteNewRecentDocumentURL:",
        (&Obj<NsUrl>) -> ();
    pub(crate) RECENT_URLS: instance NSDocumentController, c"recentDocumentURLs",
        () -> Autoreleased<NSArray>;
    pub(crate) CLEAR_RECENT: instance NSDocumentController, c"clearRecentDocuments:",
        (Option<&Obj<NSObject>>) -> ();

    pub(crate) SHARE_PICKER: instance NSSharingServicePicker, c"initWithItems:",
        (&Obj<NSArray>) -> Init<NSSharingServicePicker>;
    pub(crate) SHOW_SHARE_PICKER: instance NSSharingServicePicker,
        c"showRelativeToRect:ofView:preferredEdge:", (NSRect, &Obj<NSView>, usize) -> ();

    pub(crate) PROCESS_INFO: class NSProcessInfo, c"processInfo", () -> Shared<NSProcessInfo>;
    pub(crate) LOW_POWER: instance NSProcessInfo, c"isLowPowerModeEnabled", () -> bool;
    pub(crate) BEGIN_ACTIVITY: instance NSProcessInfo, c"beginActivityWithOptions:reason:",
        (usize, &Obj<NSString>) -> Autoreleased<NSObject>;
    pub(crate) END_ACTIVITY: instance NSProcessInfo, c"endActivity:", (&Obj<NSObject>) -> ();

    pub(crate) WORKSPACE_NOTIFICATIONS: instance NSWorkspace, c"notificationCenter",
        () -> Option<&Obj<NSNotificationCenter>>;
    pub(crate) ADD_OBSERVER: instance NSNotificationCenter,
        c"addObserver:selector:name:object:",
        (&Obj<NSObject>, Sel, Option<&Obj<NSString>>, Option<&Obj<NSObject>>) -> ();

    pub(crate) INFO_VALUE: instance NSBundle, c"objectForInfoDictionaryKey:",
        (&Obj<NSString>) -> Autoreleased<NSObject>;

    pub(crate) ACCENT_COLOR: class NSColor, c"controlAccentColor", () -> Autoreleased<NSColor>;
    pub(crate) SRGB_SPACE: class NSColorSpace, c"sRGBColorSpace", () -> Autoreleased<NSColorSpace>;
    pub(crate) CONVERT_COLOR: instance NSColor, c"colorUsingColorSpace:",
        (&Obj<NSColorSpace>) -> Autoreleased<NSColor>;
    pub(crate) RED: instance NSColor, c"redComponent", () -> f64;
    pub(crate) GREEN: instance NSColor, c"greenComponent", () -> f64;
    pub(crate) BLUE: instance NSColor, c"blueComponent", () -> f64;

    CAN_EVALUATE: instance LAContext, c"canEvaluatePolicy:error:", (isize, ObjectOut) -> bool;
    pub(crate) EVALUATE: instance LAContext, c"evaluatePolicy:localizedReason:reply:",
        (isize, &Obj<NSString>, &AuthorizationBlock) -> ();
}

c_functions! {
    #[link(name = "AppKit", kind = "framework")]
    statics {
        pub(crate) safe static NSWorkspaceWillSleepNotification: &'static Obj<NSString>;
        pub(crate) safe static NSWorkspaceDidWakeNotification: &'static Obj<NSString>;
    }
    functions {
        safe fn CGEventSourceSecondsSinceLastEventType(state: i32, event: u32) -> f64;
        safe fn IOPSCopyPowerSourcesInfo() -> Option<CfRetained<CFType>>;
        safe fn IOPSCopyPowerSourcesList(info: &CFType) -> Option<CfRetained<CFArray<CFType>>>;
        unsafe fn IOPSGetPowerSourceDescription(info: &CFType, source: NonNull<CFType>) -> Option<&CFDictionary>;
        safe fn IOPSGetProvidingPowerSourceType(info: Option<&CFType>) -> Option<&CFString>;
    }
}

pub(crate) fn trash_item(url: &Obj<NsUrl>) -> Result<bool, Error> {
    let manager = FILE_MANAGER
        .class_send(())?
        .ok_or(Error::AppKitUnavailable)?;
    Ok(TRASH_ITEM.send(manager, (url, std::ptr::null(), std::ptr::null())))
}

pub(crate) fn can_authenticate(context: &Obj<LAContext>) -> bool {
    CAN_EVALUATE.send(context, (OWNER_AUTHENTICATION, std::ptr::null()))
}

pub(crate) fn seconds_since_input() -> f64 {
    CGEventSourceSecondsSinceLastEventType(SESSION_STATE, ANY_INPUT)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Battery {
    pub(crate) in_use: bool,
    pub(crate) charging: bool,
    pub(crate) charge: Option<f64>,
}

pub(crate) fn battery() -> Battery {
    let mut battery = Battery::default();
    let Some(info) = IOPSCopyPowerSourcesInfo() else {
        return battery;
    };
    battery.in_use = IOPSGetProvidingPowerSourceType(Some(&info))
        .and_then(CFString::to_rust)
        .is_some_and(|source| source == "Battery Power");
    let Some(sources) = IOPSCopyPowerSourcesList(&info) else {
        return battery;
    };
    let internal = sources
        .iter()
        // SAFETY: `source` is a live element of the list that came from
        // `info`, and the description lives as long as `info`.
        .filter_map(|source| unsafe { IOPSGetPowerSourceDescription(&info, NonNull::from(source)) })
        .find(|source| source.text("Type").as_deref() == Some("InternalBattery"));
    if let Some(source) = internal {
        battery.charging = source.flag("Is Charging");
        battery.charge = source
            .number("Current Capacity")
            .zip(source.number("Max Capacity"))
            .filter(|(_, most)| *most > 0.0)
            .map(|(now, most)| (now / most).clamp(0.0, 1.0));
    }
    battery
}
