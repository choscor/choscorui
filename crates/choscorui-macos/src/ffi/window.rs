use super::appkit::{NSApplication, NSButton, NSControl, NSEvent, NSImage, NSResponder};
use super::appkit::{NSScreen, NSView, NSWindow};
use super::block::{Block, SpellingArgs};
use super::class::{Obj, Sel, objc_class};
use super::foundation::{NSArray, NSDictionary, NSObject, NSString, NsUrl};
use super::geometry::{NSPoint, NSRange, NSRect, NSSize};
use super::msg::{Autoreleased, messages};
use super::sdk::{c_functions, sdk_const};

objc_class!(NSColor: NSObject);
objc_class!(NSDockTile: NSObject);
objc_class!(NSImageView: NSControl: NSView: NSResponder: NSObject);
objc_class!(NSProgressIndicator: NSView: NSResponder: NSObject);
objc_class!(NSSpellChecker: NSObject);
objc_class!(NSVisualEffectView: NSView: NSResponder: NSObject);

sdk_const! {
    pub(crate) CHECK_TYPE_SPELLING: usize = 1 << 1, sdk = NSTextCheckingTypeSpelling;
    pub(crate) STYLE_FULL_SIZE_CONTENT: usize = 1 << 15,
        sdk = NSWindowStyleMaskFullSizeContentView;
    pub(crate) TITLE_VISIBLE: isize = 0, sdk = NSWindowTitleVisible;
    pub(crate) TITLE_HIDDEN: isize = 1, sdk = NSWindowTitleHidden;
    pub(crate) CLOSE_BUTTON: usize = 0, sdk = NSWindowCloseButton;
    pub(crate) MINIATURIZE_BUTTON: usize = 1, sdk = NSWindowMiniaturizeButton;
    pub(crate) ZOOM_BUTTON: usize = 2, sdk = NSWindowZoomButton;
    pub(crate) JOIN_ALL_SPACES: usize = 1, sdk = NSWindowCollectionBehaviorCanJoinAllSpaces;
    pub(crate) FULL_SCREEN_AUXILIARY: usize = 1 << 8,
        sdk = NSWindowCollectionBehaviorFullScreenAuxiliary;
    pub(crate) SHARING_NONE: usize = 0, sdk = NSWindowSharingNone;
    pub(crate) SHARING_READ_ONLY: usize = 1, sdk = NSWindowSharingReadOnly;
    pub(crate) TABBING_AUTOMATIC: isize = 0, sdk = NSWindowTabbingModeAutomatic;
    pub(crate) TABBING_PREFERRED: isize = 1, sdk = NSWindowTabbingModePreferred;
    pub(crate) ORDER_ABOVE: isize = 1, sdk = NSWindowAbove;
    pub(crate) ORDER_BELOW: isize = -1, sdk = NSWindowBelow;
    pub(crate) VIEW_FILLS_PARENT: usize = 2 | 16, sdk = NSViewWidthSizable | NSViewHeightSizable;
    pub(crate) MATERIAL_MENU: isize = 5, sdk = NSVisualEffectMaterialMenu;
    pub(crate) MATERIAL_POPOVER: isize = 6, sdk = NSVisualEffectMaterialPopover;
    pub(crate) MATERIAL_SIDEBAR: isize = 7, sdk = NSVisualEffectMaterialSidebar;
    pub(crate) MATERIAL_HEADER: isize = 10, sdk = NSVisualEffectMaterialHeaderView;
    pub(crate) MATERIAL_HUD: isize = 13, sdk = NSVisualEffectMaterialHUDWindow;
    pub(crate) MATERIAL_UNDER_WINDOW: isize = 21,
        sdk = NSVisualEffectMaterialUnderWindowBackground;
    pub(crate) NORMAL_LEVEL: i32 = 4, sdk = kCGNormalWindowLevelKey;
    pub(crate) FLOATING_LEVEL: i32 = 5, sdk = kCGFloatingWindowLevelKey;
    pub(crate) POP_UP_MENU_LEVEL: i32 = 11, sdk = kCGPopUpMenuWindowLevelKey;
    pub(crate) ATTENTION_UNTIL_ACTIVE: usize = 0, sdk = NSCriticalRequest;
    pub(crate) ATTENTION_ONCE: usize = 10, sdk = NSInformationalRequest;
    pub(crate) ACTIVATION_POLICY_ACCESSORY: isize = 1,
        sdk = NSApplicationActivationPolicyAccessory;
    pub(crate) IMAGE_ONLY: usize = 1, sdk = NSImageOnly;
    pub(crate) IMAGE_LEADING: usize = 7, sdk = NSImageLeading;
}

messages! {
    pub(crate) SET_STYLE_MASK: instance NSWindow, c"setStyleMask:", (usize) -> ();
    pub(crate) SET_TITLEBAR_TRANSPARENT: instance NSWindow, c"setTitlebarAppearsTransparent:",
        (bool) -> ();
    pub(crate) SET_TITLE_VISIBILITY: instance NSWindow, c"setTitleVisibility:", (isize) -> ();
    pub(crate) STANDARD_WINDOW_BUTTON: instance NSWindow, c"standardWindowButton:",
        (usize) -> Option<&Obj<NSButton>>;
    pub(crate) SET_CONTENT_MIN_SIZE: instance NSWindow, c"setContentMinSize:", (NSSize) -> ();
    pub(crate) SET_CONTENT_MAX_SIZE: instance NSWindow, c"setContentMaxSize:", (NSSize) -> ();
    pub(crate) SET_CONTENT_ASPECT_RATIO: instance NSWindow, c"setContentAspectRatio:",
        (NSSize) -> ();
    pub(crate) SET_CONTENT_RESIZE_INCREMENTS: instance NSWindow, c"setContentResizeIncrements:",
        (NSSize) -> ();
    pub(crate) CONTENT_LAYOUT_RECT: instance NSWindow, c"contentLayoutRect", () -> NSRect;
    pub(crate) SET_LEVEL: instance NSWindow, c"setLevel:", (isize) -> ();
    pub(crate) SET_ALPHA_VALUE: instance NSWindow, c"setAlphaValue:", (f64) -> ();
    pub(crate) SET_HAS_SHADOW: instance NSWindow, c"setHasShadow:", (bool) -> ();
    pub(crate) SET_OPAQUE: instance NSWindow, c"setOpaque:", (bool) -> ();
    pub(crate) SET_BACKGROUND_COLOR: instance NSWindow, c"setBackgroundColor:",
        (Option<&Obj<NSColor>>) -> ();
    pub(crate) SET_COLLECTION_BEHAVIOR: instance NSWindow, c"setCollectionBehavior:",
        (usize) -> ();
    pub(crate) SET_IGNORES_MOUSE_EVENTS: instance NSWindow, c"setIgnoresMouseEvents:",
        (bool) -> ();
    pub(crate) SET_SHARING_TYPE: instance NSWindow, c"setSharingType:", (usize) -> ();
    pub(crate) SET_MOVABLE: instance NSWindow, c"setMovable:", (bool) -> ();
    pub(crate) CENTER_WINDOW: instance NSWindow, c"center", () -> ();
    pub(crate) ORDER_OUT: instance NSWindow, c"orderOut:", (Option<&Obj<NSObject>>) -> ();
    pub(crate) MINIATURIZE: instance NSWindow, c"miniaturize:", (Option<&Obj<NSObject>>) -> ();
    pub(crate) DEMINIATURIZE: instance NSWindow, c"deminiaturize:",
        (Option<&Obj<NSObject>>) -> ();
    pub(crate) IS_MINIATURIZED: instance NSWindow, c"isMiniaturized", () -> bool;
    pub(crate) IS_KEY_WINDOW: instance NSWindow, c"isKeyWindow", () -> bool;
    pub(crate) SET_DOCUMENT_EDITED: instance NSWindow, c"setDocumentEdited:", (bool) -> ();
    pub(crate) IS_DOCUMENT_EDITED: instance NSWindow, c"isDocumentEdited", () -> bool;
    pub(crate) SET_REPRESENTED_URL: instance NSWindow, c"setRepresentedURL:",
        (Option<&Obj<NsUrl>>) -> ();
    pub(crate) SET_TABBING_MODE: instance NSWindow, c"setTabbingMode:", (isize) -> ();
    pub(crate) SET_TABBING_IDENTIFIER: instance NSWindow, c"setTabbingIdentifier:",
        (&Obj<NSString>) -> ();
    pub(crate) ADD_CHILD_WINDOW: instance NSWindow, c"addChildWindow:ordered:",
        (&Obj<NSWindow>, isize) -> ();
    pub(crate) PARENT_WINDOW: instance NSWindow, c"parentWindow", () -> Option<&Obj<NSWindow>>;
    pub(crate) REMOVE_CHILD_WINDOW: instance NSWindow, c"removeChildWindow:",
        (&Obj<NSWindow>) -> ();
    pub(crate) PERFORM_WINDOW_DRAG: instance NSWindow, c"performWindowDragWithEvent:",
        (&Obj<NSEvent>) -> ();

    pub(crate) SUPERVIEW: instance NSView, c"superview", () -> Option<&Obj<NSView>>;
    pub(crate) SET_HIDDEN: instance NSView, c"setHidden:", (bool) -> ();
    pub(crate) IS_HIDDEN: instance NSView, c"isHidden", () -> bool;
    pub(crate) SET_VIEW_FRAME: instance NSView, c"setFrame:", (NSRect) -> ();
    pub(crate) SET_FRAME_ORIGIN: instance NSView, c"setFrameOrigin:", (NSPoint) -> ();
    pub(crate) SET_AUTORESIZING_MASK: instance NSView, c"setAutoresizingMask:", (usize) -> ();
    pub(crate) ADD_SUBVIEW: instance NSView, c"addSubview:", (&Obj<NSView>) -> ();
    pub(crate) ADD_SUBVIEW_POSITIONED: instance NSView, c"addSubview:positioned:relativeTo:",
        (&Obj<NSView>, isize, Option<&Obj<NSView>>) -> ();
    pub(crate) REMOVE_FROM_SUPERVIEW: instance NSView, c"removeFromSuperview", () -> ();
    pub(crate) SET_MATERIAL: instance NSVisualEffectView, c"setMaterial:", (isize) -> ();

    pub(crate) CLEAR_COLOR: class NSColor, c"clearColor", () -> Autoreleased<NSColor>;
    pub(crate) WINDOW_BACKGROUND_COLOR: class NSColor, c"windowBackgroundColor",
        () -> Autoreleased<NSColor>;

    pub(crate) SCREEN_NAME: instance NSScreen, c"localizedName", () -> Autoreleased<NSString>;
    pub(crate) SCREEN_SCALE: instance NSScreen, c"backingScaleFactor", () -> f64;
    pub(crate) MOUSE_LOCATION: class NSEvent, c"mouseLocation", () -> NSPoint;

    pub(crate) DOCK_TILE: instance NSApplication, c"dockTile", () -> Option<&Obj<NSDockTile>>;
    pub(crate) SET_BADGE_LABEL: instance NSDockTile, c"setBadgeLabel:",
        (Option<&Obj<NSString>>) -> ();
    pub(crate) BADGE_LABEL: instance NSDockTile, c"badgeLabel", () -> Autoreleased<NSString>;
    pub(crate) SET_DOCK_VIEW: instance NSDockTile, c"setContentView:",
        (Option<&Obj<NSView>>) -> ();
    pub(crate) DISPLAY_DOCK_TILE: instance NSDockTile, c"display", () -> ();
    pub(crate) DOCK_TILE_SIZE: instance NSDockTile, c"size", () -> NSSize;
    pub(crate) REQUEST_ATTENTION: instance NSApplication, c"requestUserAttention:",
        (usize) -> isize;
    pub(crate) APPLICATION_ICON: instance NSApplication, c"applicationIconImage",
        () -> Option<&Obj<NSImage>>;
    pub(crate) IMAGE_VIEW: class NSImageView, c"imageViewWithImage:",
        (&Obj<NSImage>) -> Autoreleased<NSImageView>;
    pub(crate) SET_INDETERMINATE: instance NSProgressIndicator, c"setIndeterminate:",
        (bool) -> ();
    pub(crate) SET_MAX_VALUE: instance NSProgressIndicator, c"setMaxValue:", (f64) -> ();
    pub(crate) SET_DOUBLE_VALUE: instance NSProgressIndicator, c"setDoubleValue:", (f64) -> ();

    pub(crate) SPELL_CHECKER: class NSSpellChecker, c"sharedSpellChecker",
        () -> Autoreleased<NSSpellChecker>;
    pub(crate) CHECK_SPELLING: instance NSSpellChecker, c"checkSpellingOfString:startingAt:",
        (&Obj<NSString>, isize) -> NSRange;
    pub(crate) REQUEST_CHECKING: instance NSSpellChecker,
        c"requestCheckingOfString:range:types:options:inSpellDocumentWithTag:completionHandler:",
        (&Obj<NSString>, NSRange, usize, Option<&Obj<NSDictionary>>, isize, &Block<SpellingArgs>)
            -> isize;
    pub(crate) SPELLING_GUESSES: instance NSSpellChecker,
        c"guessesForWordRange:inString:language:inSpellDocumentWithTag:",
        (NSRange, &Obj<NSString>, Option<&Obj<NSString>>, isize) -> Autoreleased<NSArray>;
    pub(crate) LEARN_WORD: instance NSSpellChecker, c"learnWord:", (&Obj<NSString>) -> ();

    pub(crate) SET_IMAGE: instance NSButton, c"setImage:", (Option<&Obj<NSImage>>) -> ();
    pub(crate) SET_IMAGE_POSITION: instance NSButton, c"setImagePosition:", (usize) -> ();
    pub(crate) SET_TEMPLATE: instance NSImage, c"setTemplate:", (bool) -> ();
    pub(crate) SET_IMAGE_SIZE: instance NSImage, c"setSize:", (NSSize) -> ();
    pub(crate) SET_CONTROL_TARGET: instance NSControl, c"setTarget:",
        (Option<&Obj<NSObject>>) -> ();
    pub(crate) SET_CONTROL_ACTION: instance NSControl, c"setAction:", (Option<Sel>) -> ();
    pub(crate) PERFORM_CLICK: instance NSControl, c"performClick:",
        (Option<&Obj<NSObject>>) -> ();
    pub(crate) STATUS_ITEM_CLICKED: instance super::appkit::ChoscoruiV2AppDelegate,
        c"choscoruiStatusItemClicked:", (Option<&Obj<NSObject>>) -> ();
}

c_functions! {
    #[link(name = "CoreGraphics", kind = "framework")]
    functions {
        safe fn CGWindowLevelForKey(key: i32) -> i32;
    }
}

pub(crate) fn window_level(key: i32) -> isize {
    CGWindowLevelForKey(key) as isize
}
