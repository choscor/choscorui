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
