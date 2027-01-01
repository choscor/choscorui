mod frame;
mod title_bar;

pub use frame::{ResizeEdge, WindowFrame, WindowRegion};
pub use title_bar::TitleBar;

use choscorui_core::Point;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum TitleBarButton {
    Minimize,
    Maximize,
    Close,
}

impl TitleBarButton {
    pub const ALL: [TitleBarButton; 3] = [Self::Minimize, Self::Maximize, Self::Close];

    pub fn request(self) -> TitleBarRequest {
        match self {
            Self::Minimize => TitleBarRequest::Minimize,
            Self::Maximize => TitleBarRequest::ToggleMaximize,
            Self::Close => TitleBarRequest::Close,
        }
    }

    pub fn message_id(self, maximized: bool) -> &'static str {
        match self {
            Self::Minimize => "choscorui.titlebar.minimize",
            Self::Maximize if maximized => "choscorui.titlebar.restore",
            Self::Maximize => "choscorui.titlebar.maximize",
            Self::Close => "choscorui.titlebar.close",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TitleBarRequest {
    Move,
    Resize(ResizeEdge),
    Minimize,
    ToggleMaximize,
    Close,
    ShowWindowMenu(Point),
}

#[derive(Clone, Debug)]
pub struct TitleBarHandle(Rc<RefCell<Shared>>);

#[derive(Debug)]
struct Shared {
    title: String,
    maximized: bool,
    active: bool,
    changed: bool,
    requests: Vec<TitleBarRequest>,
}

impl Default for TitleBarHandle {
    fn default() -> Self {
        Self(Rc::new(RefCell::new(Shared {
            title: String::new(),
            maximized: false,
            active: true,
            changed: false,
            requests: Vec::new(),
        })))
    }
}

impl TitleBarHandle {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn title(&self) -> String {
        self.0.borrow().title.clone()
    }

    pub fn set_title(&self, title: impl Into<String>) {
        let mut shared = self.0.borrow_mut();
        let title = title.into();
        if shared.title != title {
            shared.title = title;
            shared.changed = true;
        }
    }

    pub fn is_maximized(&self) -> bool {
        self.0.borrow().maximized
    }

    pub fn set_maximized(&self, maximized: bool) {
        let mut shared = self.0.borrow_mut();
        if shared.maximized != maximized {
            shared.maximized = maximized;
            shared.changed = true;
        }
    }

    pub fn is_active(&self) -> bool {
        self.0.borrow().active
    }

    pub fn set_active(&self, active: bool) {
        let mut shared = self.0.borrow_mut();
        if shared.active != active {
            shared.active = active;
            shared.changed = true;
        }
    }

    pub fn take_requests(&self) -> Vec<TitleBarRequest> {
        std::mem::take(&mut self.0.borrow_mut().requests)
    }

    fn push(&self, request: TitleBarRequest) {
        self.0.borrow_mut().requests.push(request);
    }

    fn take_changed(&self) -> bool {
        std::mem::take(&mut self.0.borrow_mut().changed)
    }

    fn changed(&self) -> bool {
        self.0.borrow().changed
    }
}
