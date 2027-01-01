#![forbid(unsafe_code)]

pub mod core {
    pub use choscorui_core::*;
}

pub mod controls {
    pub use choscorui_controls::*;
}

pub mod compose {
    pub use choscorui_compose::*;
}

mod app;
mod backend;
mod context;
mod diagnostics;
mod documents;
mod menus;
mod scene;
mod windows;
pub use app::{App, AppError};
pub use backend::platform;
pub use context::{AppContext, Waker};
pub use documents::Documents;
pub use scene::{CloseReply, Scene, WindowEnv, WindowId};

pub use choscorui_core::{BackendCapabilities, Condition, KeyConvention, Support};

pub fn capabilities() -> BackendCapabilities {
    backend::capabilities()
}

pub mod prelude {
    pub use crate::capabilities;
    pub use crate::{App, AppContext, AppError, CloseReply, Documents, Scene, WindowEnv, WindowId};
    pub use choscorui_compose::Runtime;
    pub use choscorui_compose::t;
    pub use choscorui_compose::view::*;
    pub use choscorui_controls::{
        ButtonVariant, ControlKind, ControlSize, FieldOrientation, IntegerRange, SheetSide,
        ShortcutModifiers, SplitOrientation, TabsVariant, Toast, ToastPosition, ToastVariant,
        Toasts,
    };
    pub use choscorui_core::{
        Animatable, Animation, Attention, BaseColor, Catalog, Color, ColorRole, ColorScheme,
        CursorShape, DesignTokens, DesktopEvent, DesktopListener, DragFormat, DragItem,
        DragOperation, FileDialogKind, FileDialogRequest, FontWeight, Icon, LayoutDirection,
        Locale, Log, LogLevel, LogRecord, MenuRole, NotificationAction, NotificationDelivery,
        NotificationPermission, NotificationSound, Point, Rect, Screen, ServiceError, Services,
        Size, Space, Spring, StatusItemSpec, SystemAppearance, SystemNotification, TextPreset,
        TitleBar, WindowBackdrop, WindowLevel, WindowMaterial, WindowOptions, WindowPlacement,
        WindowState, WindowStyle,
    };
}

pub use choscorui_compose::{
    ComposeError, DeclarativeState, Element, Key as ElementKey, Property, PropertyBinding,
    ReactiveError, ReconcileReport, Reconciler, Runtime, StateAssignment, StateError, StateMachine,
    StateName, TransitionDescription,
};
pub use choscorui_controls::{
    Button, ButtonInput, ButtonVariant, Checkbox, CheckboxInput, CommandError, CommandId,
    CommandRegistry, CommandState, ControlContext, ControlEvent, ControlHost, ControlKind,
    ControlSize, CustomControl, GroupBox, IntegerRange, Label, PaintContext, Progress, RadioGroup,
    RadioInput, RadioOption, Recipe, Resizable, ResizableInput, ResolvedStyle,
    SemanticAction as ControlAction, Separator, SeparatorOrientation, Shortcut, ShortcutModifiers,
    ShortcutScope, Slider, SliderInput, SliderOrientation, SpinBox, SpinBoxInput, SplitOrientation,
    StackPage, StackedContainer, StyleQuery, Styles, Tab, TabInput, Tabs, TextField,
    TextFieldChange, TextFieldInput, VisualState,
};
pub use choscorui_core::{
    AccessibilityPreferences, Axis, Color, Constraints, CrossAlign, DesignTokens, Dirty,
    DisplayCommand, DisplayList, DisplayListError, EventPhase, EventReply, FormLayout, GridLayout,
    Insets, Key, KeyEvent, LayoutDirection, LayoutError, LinearLayout, Measured, NodeId, Point,
    PointerButton, PointerEvent, Rect, ScrollViewport, SemanticAction as AccessibilityAction,
    SemanticChange, SemanticEntry, SemanticNode, SemanticRole, SemanticState, SemanticText,
    SemanticTree, Size, TextBuffer, TextError, TextMotion, ThemeError, ThemeInvalidation,
    ThemeOverride, ThemeResolver, Tree, TreeError, WheelUnit,
};

#[deprecated(since = "0.1.0", note = "renamed to `PropertyBinding`")]
pub type Binding = PropertyBinding;

#[deprecated(since = "0.1.0", note = "renamed to `Progress`")]
pub type ProgressBar = Progress;

#[deprecated(since = "0.1.0", note = "renamed to `Tabs`")]
pub type TabSet = Tabs;

#[deprecated(since = "0.1.0", note = "renamed to `Resizable`")]
pub type Splitter = Resizable;

#[deprecated(since = "0.1.0", note = "renamed to `ResizableInput`")]
pub type SplitterInput = ResizableInput;

pub type Node = NodeId;

pub type Theme = DesignTokens;

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Pointer(PointerEvent),
    Key(KeyEvent),
    Text(String),
}

pub use choscorui_core::{
    MenuBarModel, MenuCommandId, MenuEntry, MenuError, MenuItemState, MenuRole, MenuShortcut,
    MenuShortcutModifiers, MenuSpec, WindowOptions,
};
