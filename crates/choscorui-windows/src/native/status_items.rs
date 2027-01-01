use super::pump::Pump;
use super::types::Error;
use super::{points, scale_of};
use crate::ffi::input::{Icon, cursor_position};
use crate::ffi::system::user_setting;
use crate::ffi::taskbar::{
    NIN_KEYSELECT, NIN_SELECT, NotifyIcon, PopupMenu, WM_CONTEXTMENU, shared_message,
};
use crate::ffi::window::{
    Creation, Handler, Hwnd, Message, POINT, RECT, WM_APP, WM_SETTINGCHANGE, create,
};
use crate::imaging::bgra;
use crate::paint::render_offscreen;
use choscorui_core::{
    DesktopEvent, DisplayList, Image, ImageSampling, MenuEntry, MenuRole, MenuSpec, Point, Rect,
    Size, StatusItemSpec,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const CLICKED: u32 = WM_APP + 2;
const ICON_SIDE: f64 = 32.0;
const THEME: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize";

pub(super) fn icon(image: &Image) -> Option<Icon> {
    Icon::from_bgra((image.width(), image.height()), &bgra(image))
}

fn inked(image: &Image, ink: u8) -> Option<Image> {
    let mut pixels = image.pixels().to_vec();
    for [red, green, blue, _] in pixels.as_chunks_mut::<4>().0 {
        [*red, *green, *blue] = [ink; 3];
    }
    Image::from_rgba8(image.width(), image.height(), pixels).ok()
}

fn fitted(image: &Image) -> Option<Image> {
    let (width, height) = (f64::from(image.width()), f64::from(image.height()));
    let scale = ICON_SIDE / width.max(height);
    let size = Size::new(width * scale, height * scale);
    let origin = Point::new(
        (ICON_SIDE - size.width) / 2.0,
        (ICON_SIDE - size.height) / 2.0,
    );
    let mut list = DisplayList::new();
    list.draw_image(
        image.clone(),
        Rect::new(origin, size),
        ImageSampling::Linear,
    )
    .ok()?;
    render_offscreen(&list, Size::new(ICON_SIDE, ICON_SIDE), 1.0).ok()
}

fn picture(spec: &StatusItemSpec) -> Option<Icon> {
    let Some(image) = &spec.image else {
        return Icon::of_program();
    };
    let dark = user_setting(THEME, "SystemUsesLightTheme") == Some(0);
    let image = fitted(image)?;
    if !spec.template {
        return icon(&image);
    }
    icon(&inked(&image, if dark { u8::MAX } else { 0 })?)
}

struct Item {
    id: u32,
    spec: StatusItemSpec,
    icon: Icon,
    shown: Option<NotifyIcon>,
}

impl Item {
    fn tooltip(&self) -> &str {
        self.spec.tooltip.as_deref().unwrap_or(&self.spec.title)
    }

    fn show(&mut self, window: Hwnd) -> bool {
        let changed = self
            .shown
            .as_ref()
            .is_some_and(|shown| shown.change(&self.icon, self.tooltip()));
        if !changed {
            self.shown = None;
            self.shown = NotifyIcon::add(window, self.id, CLICKED, &self.icon, self.tooltip());
        }
        self.shown.is_some()
    }
}

struct Shared {
    pump: Rc<Pump>,
    taskbar_created: u32,
    items: RefCell<Vec<Item>>,
    next: Cell<u32>,
    menu_open: Cell<bool>,
    report: Box<dyn Fn(DesktopEvent)>,
}

fn choices(menu: &PopupMenu, entries: &[MenuEntry], events: &mut Vec<DesktopEvent>) {
    for entry in entries {
        match entry {
            MenuEntry::Command { command, state } => {
                events.push(DesktopEvent::StatusMenu(*command));
                menu.add_item(
                    events.len(),
                    &label(&state.title),
                    state.enabled,
                    state.checked,
                );
            }
            MenuEntry::Submenu { title, entries } => {
                if let Some(inner) = PopupMenu::new() {
                    choices(&inner, entries, events);
                    menu.add_menu(&label(title), inner);
                }
            }
            MenuEntry::Role {
                role: MenuRole::Quit,
                title,
            } => {
                events.push(DesktopEvent::QuitRequested);
                menu.add_item(events.len(), &label(title), true, false);
            }
            MenuEntry::Role { .. } => {}
            MenuEntry::Separator => {
                menu.add_separator();
            }
        }
    }
}

fn label(title: &str) -> String {
    title.replace('&', "&&")
}

impl Shared {
    fn open_menu(&self, window: Hwnd, menu: &MenuSpec, at: (i32, i32)) {
        let Some(popup) = PopupMenu::new() else {
            return;
        };
        let mut events = Vec::new();
        choices(&popup, &menu.entries, &mut events);
        window.activate();
        self.menu_open.set(true);
        let chosen = self.pump.modal(window, || popup.choose(window, at));
        self.menu_open.set(false);
        if let Some(event) = chosen.checked_sub(1).and_then(|index| events.get(index)) {
            (self.report)(event.clone());
        }
    }

    fn clicked(&self, window: Hwnd, event: u32, id: u32) {
        let (identifier, menu, frame) = {
            let items = self.items.borrow();
            let Some(item) = items.iter().find(|item| item.id == id) else {
                return;
            };
            let frame = item.shown.as_ref().and_then(NotifyIcon::rect);
            (item.spec.identifier.clone(), item.spec.menu.clone(), frame)
        };
        let pointer = cursor_position();
        let frame = frame.unwrap_or(RECT {
            left: pointer.x,
            top: pointer.y,
            right: pointer.x,
            bottom: pointer.y,
        });
        match menu {
            Some(menu) => {
                let POINT { x, y } = pointer;
                self.open_menu(window, &menu, (x, y));
            }
            None if event != WM_CONTEXTMENU => (self.report)(DesktopEvent::StatusClicked {
                identifier,
                frame: points(frame, scale_of(window.dpi())),
            }),
            None => {}
        }
    }

    fn show_again(&self, window: Hwnd, draw: bool) {
        for item in self.items.borrow_mut().iter_mut() {
            if draw {
                if !item.spec.template {
                    continue;
                }
                if let Some(icon) = picture(&item.spec) {
                    item.icon = icon;
                }
            } else {
                item.shown = None;
            }
            item.show(window);
        }
    }
}

impl Handler for Shared {
    fn message(&self, window: Hwnd, message: &Message) -> Option<isize> {
        if Pump::is_modal_timer(message) {
            self.pump.breathe();
            return Some(0);
        }
        if message.id == self.taskbar_created {
            self.show_again(window, false);
            return Some(0);
        }
        match message.id {
            CLICKED => {
                let event = Message::low_word(message.lparam as usize);
                let id = Message::high_word(message.lparam as usize);
                let wanted = [NIN_SELECT, NIN_KEYSELECT, WM_CONTEXTMENU].contains(&event);
                if wanted && !self.menu_open.get() {
                    self.clicked(window, event, id);
                }
                Some(0)
            }
            WM_SETTINGCHANGE => {
                self.show_again(window, true);
                None
            }
            _ => None,
        }
    }
}

pub struct StatusItems {
    shared: Rc<Shared>,
    window: Hwnd,
}

impl StatusItems {
    pub(super) fn new(
        pump: &Rc<Pump>,
        report: impl Fn(DesktopEvent) + 'static,
    ) -> Result<Self, Error> {
        let shared = Rc::new(Shared {
            pump: Rc::clone(pump),
            taskbar_created: shared_message("TaskbarCreated"),
            items: RefCell::default(),
            next: Cell::new(1),
            menu_open: Cell::new(false),
            report: Box::new(report),
        });
        let creation = Creation {
            title: "",
            style: 0,
            extended: 0,
            frame: RECT::default(),
            parent: None,
        };
        let window = create(&creation, shared.clone())
            .ok_or(Error::Window("the window of the status items"))?;
        Ok(Self { shared, window })
    }

    pub fn set(&self, specs: &[StatusItemSpec]) -> Result<(), Error> {
        let failed = || Error::Window("a status item");
        let mut items = self.shared.items.borrow_mut();
        items.retain(|item| {
            specs
                .iter()
                .any(|spec| spec.identifier == item.spec.identifier)
        });
        for spec in specs {
            let known = items
                .iter_mut()
                .find(|item| item.spec.identifier == spec.identifier);
            if let Some(item) = known {
                if item.spec == *spec && item.shown.is_some() {
                    continue;
                }
                if item.spec.image != spec.image || item.spec.template != spec.template {
                    item.icon = picture(spec).ok_or_else(failed)?;
                }
                item.spec = spec.clone();
                item.show(self.window).then_some(()).ok_or_else(failed)?;
                continue;
            }
            let id = self.shared.next.replace(self.shared.next.get() + 1);
            let mut item = Item {
                id,
                spec: spec.clone(),
                icon: picture(spec).ok_or_else(failed)?,
                shown: None,
            };
            item.show(self.window).then_some(()).ok_or_else(failed)?;
            items.push(item);
        }
        Ok(())
    }
}

impl Drop for StatusItems {
    fn drop(&mut self) {
        self.shared.items.borrow_mut().clear();
        self.window.destroy();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ffi::window::{WM_KEYDOWN, dispatch_waiting_message};
    use choscorui_core::{MenuCommandId, MenuItemState};
    use std::time::Duration;

    const DOWN: usize = 0x28;
    const ENTER: usize = 0x0D;

    fn picture_of(ink: u8) -> Image {
        Image::from_fn(40, 20, |x, _| [ink, 0, 0, if x < 20 { 255 } else { 0 }])
    }

    #[test]
    fn template_pictures_take_the_ink_of_the_taskbar_and_keep_their_shape() {
        let image = inked(&fitted(&picture_of(9)).unwrap(), u8::MAX).unwrap();
        assert_eq!((image.width(), image.height()), (32, 32));
        let pixel = |x: usize, y: usize| &image.pixels()[(y * 32 + x) * 4..][..4];
        assert_eq!(pixel(4, 16), [255, 255, 255, 255]);
        assert_eq!(pixel(28, 16)[3], 0);
        assert_eq!(pixel(4, 2)[3], 0);
    }

    #[test]
    fn a_click_reports_the_item_and_a_menu_reports_its_choice() {
        if std::env::var_os("CHOSCORUI_RUN_WINDOWS_SMOKE").is_none() {
            return;
        }
        let pump = Pump::new().unwrap();
        let events: Rc<RefCell<Vec<DesktopEvent>>> = Rc::default();
        let inner = Rc::clone(&events);
        let report = move |event| inner.borrow_mut().push(event);
        let items = StatusItems::new(&pump, report).unwrap();
        let mut plain = StatusItemSpec::new("Plain").identifier("plain");
        plain.image = Some(picture_of(9));
        let mut menu = StatusItemSpec::new("Menu").identifier("menu");
        menu.menu = Some(MenuSpec::new(
            "Menu",
            vec![
                MenuEntry::command(MenuCommandId(1), MenuItemState::new("One")),
                MenuEntry::separator(),
                MenuEntry::command(MenuCommandId(2), MenuItemState::new("Two")),
            ],
        ));
        items.set(&[plain.clone(), menu.clone()]).unwrap();
        let click = |id: isize| {
            let detail = id << 16 | NIN_SELECT as isize;
            assert!(items.window.post(CLICKED, 0, detail));
        };
        click(1);
        pump.run(Duration::from_millis(10));
        let clicked = events.take();
        assert!(
            matches!(&clicked[..], [DesktopEvent::StatusClicked { identifier, .. }] if identifier == "plain"),
            "{clicked:?}"
        );
        click(2);
        for key in [DOWN, DOWN, ENTER] {
            assert!(items.window.post(WM_KEYDOWN, key, 0));
        }
        for _ in 0..50 {
            pump.run(Duration::from_millis(10));
        }
        assert_eq!(events.take(), [DesktopEvent::StatusMenu(MenuCommandId(2))]);
        plain.tooltip = Some("Tên mới".into());
        items.set(&[plain]).unwrap();
        click(2);
        pump.run(Duration::from_millis(10));
        assert!(events.take().is_empty());
        items.set(&[]).unwrap();
        drop(items);
        pump.close();
        while dispatch_waiting_message() {}
    }
}
