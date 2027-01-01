use super::{IntoLive, Live, ViewHost};
use choscorui_controls::{EditCommand, ShortcutModifiers};
use choscorui_core::{
    Key, KeyEvent, MenuRole, MenuShortcut, Rect, Size, WindowCommand, WindowState, WindowStyle,
};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AppAction {
    Quit,
    RequestQuit,
    Relaunch,
    Perform(MenuRole),
}

#[derive(Clone, Debug, PartialEq)]
pub enum WindowAction {
    Close,
    RequestClose,
    Run(WindowCommand),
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

    pub fn relaunch(&self) {
        self.queue.push(AppAction::Relaunch);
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

#[derive(Clone, Debug)]
pub struct WindowActions {
    queue: Queue<WindowAction>,
    style: Rc<RefCell<WindowStyle>>,
    state: Live<WindowState>,
}

impl Default for WindowActions {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowActions {
    pub fn new() -> Self {
        Self::tracking(WindowStyle::default(), WindowState::default())
    }

    pub fn tracking<M>(style: WindowStyle, state: impl IntoLive<WindowState, M>) -> Self {
        Self {
            queue: Queue::default(),
            style: Rc::new(RefCell::new(style)),
            state: state.into_live(),
        }
    }

    pub fn state(&self) -> WindowState {
        self.state.get()
    }

    pub fn style(&self) -> WindowStyle {
        self.style.borrow().clone()
    }

    pub fn restyle(&self, change: impl FnOnce(&mut WindowStyle)) -> bool {
        let mut style = self.style();
        change(&mut style);
        let valid = style.is_valid();
        if valid && *self.style.borrow() != style {
            self.style.replace(style.clone());
            self.run(WindowCommand::Restyle(style));
        }
        valid
    }

    pub fn run(&self, command: WindowCommand) {
        self.queue.push(WindowAction::Run(command));
    }

    pub fn close(&self) {
        self.queue.push(WindowAction::Close);
    }

    pub fn request_close(&self) {
        self.queue.push(WindowAction::RequestClose);
    }

    pub fn set_frame(&self, frame: Rect) {
        self.run(WindowCommand::SetFrame(frame));
    }

    pub fn resize(&self, content: Size) {
        self.run(WindowCommand::SetContentSize(content));
    }

    pub fn center(&self) {
        self.run(WindowCommand::Center);
    }

    pub fn show(&self) {
        self.run(WindowCommand::Show);
    }

    pub fn hide(&self) {
        self.run(WindowCommand::Hide);
    }

    pub fn focus(&self) {
        self.run(WindowCommand::Focus);
    }

    pub fn minimize(&self) {
        self.run(WindowCommand::Minimize);
    }

    pub fn restore(&self) {
        self.run(WindowCommand::Restore);
    }

    pub fn zoom(&self) {
        self.run(WindowCommand::Zoom);
    }

    pub fn set_full_screen(&self, full_screen: bool) {
        self.run(WindowCommand::SetFullScreen(full_screen));
    }

    pub fn set_edited(&self, edited: bool) {
        self.run(WindowCommand::SetEdited(edited));
    }

    pub fn set_document(&self, path: Option<&Path>) {
        self.run(WindowCommand::SetDocument(path.map(Path::to_owned)));
    }

    pub fn begin_drag(&self) {
        self.run(WindowCommand::BeginDrag);
    }

    pub fn take(&self) -> Vec<WindowAction> {
        self.queue.take()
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
