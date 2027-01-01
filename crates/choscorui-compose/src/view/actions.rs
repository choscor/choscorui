use super::ViewHost;
use choscorui_controls::{EditCommand, ShortcutModifiers};
use choscorui_core::{Key, KeyEvent, MenuRole, MenuShortcut};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AppAction {
    Quit,
    RequestQuit,
    Perform(MenuRole),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WindowAction {
    Close,
    RequestClose,
}

#[derive(Debug)]
struct Queue<T>(Rc<RefCell<Vec<T>>>);

impl<T> Clone for Queue<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> Default for Queue<T> {
    fn default() -> Self {
        Self(Rc::default())
    }
}

impl<T> Queue<T> {
    fn push(&self, action: T) {
        self.0.borrow_mut().push(action);
    }

    fn take(&self) -> Vec<T> {
        self.0.take()
    }
}

#[derive(Clone, Debug, Default)]
pub struct AppActions {
    name: Rc<str>,
    queue: Queue<AppAction>,
}

impl AppActions {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.into(),
            queue: Queue::default(),
        }
    }

    #[must_use]
    pub fn named(mut self, name: &str) -> Self {
        self.name = name.into();
        self
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn quit(&self) {
        self.queue.push(AppAction::Quit);
    }

    pub fn request_quit(&self) {
        self.queue.push(AppAction::RequestQuit);
    }

    pub fn perform(&self, role: MenuRole) {
        self.queue.push(AppAction::Perform(role));
    }

    pub fn take(&self) -> Vec<AppAction> {
        self.queue.take()
    }
}

#[derive(Clone, Debug, Default)]
pub struct WindowActions(Queue<WindowAction>);

impl WindowActions {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn close(&self) {
        self.0.push(WindowAction::Close);
    }

    pub fn request_close(&self) {
        self.0.push(WindowAction::RequestClose);
    }

    pub fn take(&self) -> Vec<WindowAction> {
        self.0.take()
    }
}

impl ViewHost {
    pub fn choose_role(&mut self, role: MenuRole) -> bool {
        let Some(command) = EditCommand::from_role(role) else {
            return false;
        };
        if self.edit(command) {
            return true;
        }
        let Some(MenuShortcut { key, modifiers }) = role.shortcut() else {
            return false;
        };
        let Some(key) = key.chars().next().map(Key::Character) else {
            return false;
        };
        let modifiers = ShortcutModifiers {
            shift: modifiers.shift,
            control: modifiers.control,
            option: modifiers.option,
            command: modifiers.command,
        }
        .logical(self.key_convention());
        let pressed = self.key(KeyEvent::Down { key, repeat: false }, modifiers);
        self.key(KeyEvent::Up { key }, modifiers);
        pressed
    }
}
