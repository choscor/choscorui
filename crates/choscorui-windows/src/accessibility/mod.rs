mod element;
mod text;

pub(crate) use element::{Element, Pattern, Step, Value};
pub(crate) use text::{End, TextRange};

use crate::Window;
use crate::ffi::automation::{self, Event};
use crate::ffi::window::{Hwnd, POINT};
use crate::native::WindowShared;
use choscorui_core::{
    AccessibleChange, AccessibleRequest, AccessibleTree, AnnouncementPriority, Point, Rect,
    SemanticAction, SemanticEntry, semantic_text,
};
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::{Rc, Weak};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Refusal {
    Gone,
    Disabled,
    Invalid,
}

pub(crate) struct Model {
    window: Weak<WindowShared>,
    tree: RefCell<AccessibleTree>,
    requests: RefCell<Vec<AccessibleRequest>>,
}

impl Model {
    fn shared(&self) -> Option<Rc<WindowShared>> {
        self.window.upgrade().filter(|window| !window.closed.get())
    }

    pub(crate) fn hwnd(&self) -> Option<Hwnd> {
        self.shared().map(|window| window.hwnd.get())
    }

    fn on_screen(&self, rect: Rect) -> Option<[f64; 4]> {
        let window = self.shared()?;
        let scale = window.scale.get();
        let origin = window.hwnd.get().to_screen(POINT { x: 0, y: 0 });
        Some([
            f64::from(origin.x) + rect.min_x() * scale,
            f64::from(origin.y) + rect.min_y() * scale,
            rect.size.width * scale,
            rect.size.height * scale,
        ])
    }

    fn in_window(&self, x: f64, y: f64) -> Option<Point> {
        let window = self.shared()?;
        let scale = window.scale.get();
        let origin = window.hwnd.get().to_screen(POINT { x: 0, y: 0 });
        Some(Point::new(
            (x - f64::from(origin.x)) / scale,
            (y - f64::from(origin.y)) / scale,
        ))
    }

    fn request(
        &self,
        node: u64,
        action: SemanticAction,
        value: Option<String>,
    ) -> Result<(), Refusal> {
        let tree = self.tree.borrow();
        let entry = &tree.node(node).ok_or(Refusal::Gone)?.entry;
        if entry.node.state.disabled {
            return Err(Refusal::Disabled);
        }
        let request = tree.request(node, action, value).ok_or(Refusal::Invalid)?;
        self.requests.borrow_mut().push(request);
        Ok(())
    }
}

pub struct AccessibleWindow {
    model: Rc<Model>,
    window: Rc<WindowShared>,
}

impl AccessibleWindow {
    pub fn new(window: &Window) -> Self {
        let window = Rc::clone(&window.shared);
        let model = Rc::new(Model {
            window: Rc::downgrade(&window),
            tree: RefCell::default(),
            requests: RefCell::default(),
        });
        *window.accessible.borrow_mut() = Some(Rc::clone(&model));
        Self { model, window }
    }

    fn element(&self, node: Option<u64>) -> Element {
        Element::new(&self.model, node)
    }

    pub fn publish(&self, snapshot: &[SemanticEntry]) {
        let changes = self.model.tree.borrow_mut().reconcile(snapshot);
        if changes.is_empty() || !automation::has_listeners() {
            return;
        }
        let mut changed_lists = HashSet::new();
        for change in changes {
            match change {
                AccessibleChange::Children { parent, .. } => {
                    if changed_lists.insert(parent) {
                        automation::children_changed(&self.element(parent));
                    }
                }
                AccessibleChange::Entry { node, before } => self.entry_changed(node, &before),
                AccessibleChange::Focus { node } => {
                    automation::raise(&self.element(Some(node)), Event::Focus);
                }
            }
        }
    }

    fn entry_changed(&self, node: u64, before: &SemanticEntry) {
        let after = {
            let tree = self.model.tree.borrow();
            let Some(after) = tree.node(node) else {
                return;
            };
            after.entry.clone()
        };
        let element = self.element(Some(node));
        let properties = element::observed(before)
            .into_iter()
            .zip(element::observed(&after));
        for ((id, old), (_, new)) in properties {
            if old != new {
                automation::property_changed(&element, id, old, new);
            }
        }
        let selected = |entry: &SemanticEntry| element::is_selected(entry) == Some(true);
        if selected(&after) && !selected(before) {
            automation::raise(&element, Event::Selected);
        }
        if after.node.text.is_some() {
            if semantic_text::content(before) != semantic_text::content(&after) {
                automation::raise(&element, Event::Text);
            }
            if before.node.text != after.node.text {
                automation::raise(&element, Event::TextSelection);
            }
        }
    }

    pub fn announce(&self, text: &str, priority: AnnouncementPriority) {
        if automation::has_listeners() {
            let focused = self.model.tree.borrow().focused;
            automation::announce(&self.element(focused), text, priority);
        }
    }

    pub fn take_requests(&self) -> Vec<AccessibleRequest> {
        self.model.requests.take()
    }
}

impl Drop for AccessibleWindow {
    fn drop(&mut self) {
        self.window.accessible.take();
        automation::disconnect(&self.element(None), self.window.hwnd.get());
    }
}

pub(crate) fn root(model: &Rc<Model>) -> Element {
    Element::new(model, None)
}
