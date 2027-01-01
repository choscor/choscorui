use choscorui_core::{GestureEvent, KeyEvent, PointerDetails, PointerEvent, Rect, Size};
use std::fmt;
use std::ops::Range;

#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Error {
    WrongThread,
    InvalidSize,
    InvalidTitle,
    InvalidInterval,
    InvalidCursor,
    NoDisplay(String),
    Library(crate::LoadError),
    MissingProtocol(&'static str),
    Connection(String),
    Closed,
    UnsupportedFormat,
    NoDragEvent,
    InvalidClipboardText,
    ClipboardWriteFailed,
    Capture(crate::CairoError),
    Unsupported(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WrongThread => f.write_str("the backend must be used from its UI thread"),
            Self::InvalidSize => f.write_str("the size must be positive and finite"),
            Self::InvalidTitle => f.write_str("the title contains an interior NUL character"),
            Self::InvalidInterval => f.write_str("the interval must be positive and finite"),
            Self::InvalidCursor => f.write_str("the custom cursor image or hotspot is invalid"),
            Self::NoDisplay(reason) => write!(f, "no display server: {reason}"),
            Self::Library(error) => write!(f, "{error}"),
            Self::MissingProtocol(name) => write!(f, "the display server does not offer {name}"),
            Self::Connection(reason) => write!(f, "the display connection failed: {reason}"),
            Self::Closed => f.write_str("the window is closed"),
            Self::UnsupportedFormat => f.write_str("the drag or clipboard format is not supported"),
            Self::NoDragEvent => {
                f.write_str("a drag can only start while handling a pointer event")
            }
            Self::InvalidClipboardText => {
                f.write_str("the clipboard text or a file path of it is invalid")
            }
            Self::ClipboardWriteFailed => {
                f.write_str("the display server refused the clipboard write")
            }
            Self::Unsupported(what) => write!(f, "the desktop does not support {what}"),
            Self::Capture(error) => write!(f, "the capture failed: {error}"),
        }
    }
}

impl std::error::Error for Error {}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Modifiers {
    pub shift: bool,
    pub control: bool,
    pub option: bool,
    pub command: bool,
    pub caps_lock: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ImeEvent {
    SetMarkedText {
        text: String,
        selected_utf16: Range<usize>,
        replacement_utf16: Option<Range<usize>>,
    },
    CommitText {
        text: String,
        replacement_utf16: Option<Range<usize>>,
    },
    Unmark,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextInputState {
    pub active: bool,
    pub text: String,
    pub selected_utf16: Range<usize>,
    pub marked_utf16: Option<Range<usize>>,
    pub caret: Rect,
    pub secure: bool,
    pub captures_keys: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum WindowEvent {
    Resized {
        size: Size,
        scale: f64,
    },
    ScaleChanged {
        scale: f64,
    },
    Focused(bool),
    CloseRequested,
    Closing,
    Pointer {
        event: PointerEvent,
        modifiers: Modifiers,
        details: PointerDetails,
    },
    Key {
        event: KeyEvent,
        modifiers: Modifiers,
    },
    Gesture {
        event: GestureEvent,
        modifiers: Modifiers,
    },
    Text {
        text: String,
    },
    Ime(ImeEvent),
    Occluded(bool),
    Drag(choscorui_core::DragEvent),
    DragEnded(choscorui_core::DragOperation),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Painter {
    Gles,
    Cairo,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PaintTiming {
    pub finished: std::time::Instant,
    pub duration: std::time::Duration,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ResizeEdge {
    Top = 1,
    Bottom = 2,
    Left = 4,
    TopLeft = 5,
    BottomLeft = 6,
    Right = 8,
    TopRight = 9,
    BottomRight = 10,
}
