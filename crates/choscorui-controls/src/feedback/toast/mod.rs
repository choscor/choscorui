mod toaster;

use crate::style::ToastVariant;
use std::cell::RefCell;
use std::rc::Rc;

pub use toaster::Toaster;

pub const TOAST_DURATION: f64 = 4.0;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ToastId(pub u64);

#[derive(Clone, Debug, PartialEq)]
pub struct Toast {
    pub title: String,
    pub description: String,
    pub variant: ToastVariant,
    pub action: Option<String>,
    pub duration: Option<f64>,
}

impl Toast {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            description: String::new(),
            variant: ToastVariant::Default,
            action: None,
            duration: Some(TOAST_DURATION),
        }
    }

    #[must_use]
    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    #[must_use]
    pub fn with_variant(mut self, variant: ToastVariant) -> Self {
        if variant == ToastVariant::Loading {
            self.duration = None;
        } else if self.variant == ToastVariant::Loading && self.duration.is_none() {
            self.duration = Some(TOAST_DURATION);
        }
        self.variant = variant;
        self
    }

    #[must_use]
    pub fn with_action(mut self, label: impl Into<String>) -> Self {
        self.action = Some(label.into());
        self
    }

    #[must_use]
    pub fn with_duration(mut self, seconds: Option<f64>) -> Self {
        self.duration = seconds;
        self
    }
}

#[derive(Clone, Debug, PartialEq)]
enum ToastOp {
    Push(ToastId, Toast),
    Update(ToastId, Toast),
    Dismiss(ToastId),
}

#[derive(Debug, Default)]
struct Queue {
    next: u64,
    ops: Vec<ToastOp>,
}

#[derive(Clone, Debug, Default)]
pub struct Toasts(Rc<RefCell<Queue>>);

impl Toasts {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&self, toast: Toast) -> ToastId {
        let mut queue = self.0.borrow_mut();
        queue.next += 1;
        let id = ToastId(queue.next);
        queue.ops.push(ToastOp::Push(id, toast));
        id
    }

    pub fn update(&self, id: ToastId, toast: Toast) {
        self.0.borrow_mut().ops.push(ToastOp::Update(id, toast));
    }

    pub fn dismiss(&self, id: ToastId) {
        self.0.borrow_mut().ops.push(ToastOp::Dismiss(id));
    }

    fn pending(&self) -> bool {
        !self.0.borrow().ops.is_empty()
    }

    fn take(&self) -> Vec<ToastOp> {
        std::mem::take(&mut self.0.borrow_mut().ops)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ToastPosition {
    TopStart,
    TopCenter,
    TopEnd,
    BottomStart,
    BottomCenter,
    #[default]
    BottomEnd,
}

impl ToastPosition {
    fn top(self) -> bool {
        matches!(self, Self::TopStart | Self::TopCenter | Self::TopEnd)
    }
}
