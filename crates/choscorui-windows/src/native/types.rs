use crate::PaintError;
use std::fmt;

#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Error {
    InvalidSize,
    InvalidTitle,
    InvalidInterval,
    InvalidCursor,
    Closed,
    Window(&'static str),
    Capture(PaintError),
    InvalidClipboardText,
    UnsupportedFormat,
    ClipboardBusy,
    NoDragEvent,
    Unsupported(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSize => f.write_str("the size must be positive and finite"),
            Self::InvalidTitle => f.write_str("the title contains an interior NUL character"),
            Self::InvalidInterval => f.write_str("the interval must be positive and finite"),
            Self::InvalidCursor => f.write_str("the custom cursor image or hotspot is invalid"),
            Self::Closed => f.write_str("the window is closed"),
            Self::Window(what) => write!(f, "Windows could not create {what}"),
            Self::Capture(error) => write!(f, "the capture failed: {error}"),
            Self::InvalidClipboardText => {
                f.write_str("the text has a NUL character or the path is not absolute")
            }
            Self::UnsupportedFormat => f.write_str("the data format is not supported"),
            Self::NoDragEvent => f.write_str("a drag needs a pressed left button"),
            Self::ClipboardBusy => f.write_str("another program uses the clipboard"),
            Self::Unsupported(what) => write!(f, "Windows does not support {what}"),
        }
    }
}

impl std::error::Error for Error {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Painter {
    Hardware,
    Software,
}
