use super::window::WindowShared;
use crate::ffi::input::Icon;
use crate::ffi::taskbar::{TaskbarButtons, flash, shared_message};
use crate::ffi::window::Hwnd;
use crate::paint::render_offscreen;
use choscorui_core::{
    Attention, Color, DisplayList, FontWeight, Point, Rect, Size, TextRun, TextShaper, TextStyle,
};
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;

const BADGE_SIDE: f64 = 16.0;
const BADGE_SCALE: f64 = 2.0;
const BADGE_COLOR: Color = Color::rgb8(196, 43, 28);
const BADGE_LETTERS: usize = 3;
const FLASHES: u32 = 3;

struct Badge {
    text: String,
    icon: Icon,
}

pub(super) struct Taskbar {
    created: u32,
    buttons: OnceCell<Option<TaskbarButtons>>,
    progress: Cell<Option<f64>>,
    badge: RefCell<Option<Badge>>,
}

fn draw(text: &str) -> Option<Icon> {
    let mut list = DisplayList::new();
    let side = Size::new(BADGE_SIDE, BADGE_SIDE);
    let frame = Rect::new(Point::new(0.0, 0.0), side);
    list.fill_rounded_rect(frame, BADGE_SIDE / 2.0, BADGE_COLOR)
        .ok()?;
    let shown: String = text.chars().take(BADGE_LETTERS).collect();
    let size = match shown.chars().count() {
        0 | 1 => 11.0,
        2 => 9.0,
        _ => 7.0,
    };
    let style = TextStyle::new("system-ui", size).with_weight(FontWeight::BOLD);
    let layout = crate::WindowsTextShaper.shape(&shown, &style, None).ok()?;
    let line = layout.lines().first()?;
    let baseline = Point::new(
        (BADGE_SIDE - line.width) / 2.0,
        (BADGE_SIDE - layout.size().height) / 2.0 + line.baseline,
    );
    let run = TextRun {
        family: &style.family,
        size,
        weight: style.weight,
        slant: style.slant,
        tracking: 0.0,
    };
    list.draw_text_run(baseline, &shown, &run, Color::WHITE)
        .ok()?;
    super::status_items::icon(&render_offscreen(&list, side, BADGE_SCALE).ok()?)
}

impl Taskbar {
    pub(super) fn new() -> Self {
        Self {
            created: shared_message("TaskbarButtonCreated"),
            buttons: OnceCell::new(),
            progress: Cell::new(None),
            badge: RefCell::new(None),
        }
    }

    fn buttons(&self) -> Option<&TaskbarButtons> {
        self.buttons
            .get_or_init(|| TaskbarButtons::new().ok())
            .as_ref()
    }

    pub(super) fn is_created(&self, message: u32) -> bool {
        message == self.created
    }

    pub(super) fn apply(&self, window: Hwnd) {
        if self.progress.get().is_none() && self.badge.borrow().is_none() {
            return;
        }
        self.show_progress(window);
        self.show_badge(window);
    }

    fn show_progress(&self, window: Hwnd) -> bool {
        self.buttons()
            .is_some_and(|buttons| buttons.set_progress(window, self.progress.get()).is_ok())
    }

    fn show_badge(&self, window: Hwnd) -> bool {
        let badge = self.badge.borrow();
        let badge = badge
            .as_ref()
            .map(|badge| (&badge.icon, badge.text.as_str()));
        self.buttons()
            .is_some_and(|buttons| buttons.set_badge(window, badge).is_ok())
    }

    pub(super) fn set_progress(&self, windows: &[Rc<WindowShared>], fraction: Option<f64>) -> bool {
        self.progress.set(fraction);
        windows
            .iter()
            .all(|window| self.show_progress(window.hwnd.get()))
    }

    pub(super) fn set_badge(&self, windows: &[Rc<WindowShared>], text: Option<&str>) -> bool {
        let badge = match text.filter(|text| !text.is_empty()) {
            Some(text) => {
                let Some(icon) = draw(text) else {
                    return false;
                };
                let text = text.to_owned();
                Some(Badge { text, icon })
            }
            None => None,
        };
        let old = self.badge.replace(badge);
        let shown = windows
            .iter()
            .all(|window| self.show_badge(window.hwnd.get()));
        drop(old);
        shown
    }
}

pub(super) fn request_attention(windows: &[Rc<WindowShared>], attention: Attention) {
    if windows.iter().any(|window| window.focused.get()) {
        return;
    }
    let count = match attention {
        Attention::Once => Some(FLASHES),
        Attention::UntilActive => None,
    };
    if let Some(window) = windows.iter().rev().find(|window| window.visible.get()) {
        flash(window.hwnd.get(), count);
    }
}
