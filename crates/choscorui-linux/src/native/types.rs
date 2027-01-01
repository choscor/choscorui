use std::fmt;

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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Painter {
    Gles,
    Cairo,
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
