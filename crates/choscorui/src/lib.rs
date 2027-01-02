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
pub use scene::{CloseReply, Openings, Scene, WindowEnv, WindowId};

pub use choscorui_core::{
    BackendCapabilities, Condition, DisplayCommand, KeyConvention, MenuCommandId, MenuEntry,
    SemanticEntry, Support, WindowOptions,
};

pub fn capabilities() -> BackendCapabilities {
    backend::capabilities()
}

pub use choscorui_compose::{Property, Runtime};
pub use choscorui_controls::ControlKind;
