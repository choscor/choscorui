use crate::context::{CloseHandler, Root};
use choscorui_compose::view::{AnyView, Env, IntoLive, Live, View};
use choscorui_core::WindowOptions;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CloseReply {
    Close,
    Keep,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct WindowId(pub(crate) u64);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Parent {
    pub(crate) window: WindowId,
    pub(crate) modal: bool,
}

#[derive(Clone)]
pub struct Scene {
    pub(crate) options: WindowOptions,
    pub(crate) title: Option<Live<String>>,
    pub(crate) root: Root,
    pub(crate) restore: Option<String>,
    pub(crate) on_close_request: Option<CloseHandler>,
    pub(crate) id: Option<String>,
    pub(crate) parent: Option<Parent>,
    pub(crate) hidden: bool,
}

impl Scene {
    pub fn new<V: View>(options: WindowOptions, root: impl Fn() -> V + 'static) -> Self {
        Self {
            options,
            title: None,
            root: Rc::new(move || root().into_any()),
            restore: None,
            on_close_request: None,
            id: None,
            parent: None,
            hidden: false,
        }
    }

    #[must_use]
    pub fn title<M>(mut self, title: impl IntoLive<String, M>) -> Self {
        self.title = Some(title.into_live());
        self
    }

    #[must_use]
    pub fn id(mut self, id: &str) -> Self {
        self.id = Some(id.to_owned());
        self
    }

    #[must_use]
    pub fn child_of(mut self, window: WindowId) -> Self {
        self.parent = Some(Parent {
            window,
            modal: false,
        });
        self
    }

    #[must_use]
    pub fn modal_to(mut self, window: WindowId) -> Self {
        self.parent = Some(Parent {
            window,
            modal: true,
        });
        self
    }

    #[must_use]
    pub fn start_hidden(mut self) -> Self {
        self.hidden = true;
        self
    }

    #[must_use]
    pub fn restore_geometry(mut self, key: &str) -> Self {
        self.restore = Some(key.to_owned());
        self
    }

    pub fn options(&self) -> &WindowOptions {
        &self.options
    }

    pub fn view(&self) -> AnyView {
        (self.root)()
    }

    pub fn close_reply(&self) -> CloseReply {
        self.on_close_request
            .as_ref()
            .map_or(CloseReply::Close, |ask| ask())
    }

    #[must_use]
    pub fn on_close_request(mut self, ask: impl Fn() -> CloseReply + 'static) -> Self {
        self.on_close_request = Some(Rc::new(ask));
        self
    }
}

#[derive(Clone, Default)]
pub struct Openings(Rc<RefCell<Vec<Scene>>>);

impl Openings {
    pub fn take(&self) -> Vec<Scene> {
        self.0.take()
    }
}

pub trait WindowEnv {
    fn open_window(&self, scene: Scene) -> bool;
    fn window_id(&self) -> Option<WindowId>;
}

impl WindowEnv for Env {
    fn open_window(&self, scene: Scene) -> bool {
        self.value::<Openings>()
            .map(|openings| openings.0.borrow_mut().push(scene))
            .is_some()
    }

    fn window_id(&self) -> Option<WindowId> {
        self.value::<WindowId>().copied()
    }
}
