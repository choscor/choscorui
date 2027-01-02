pub(super) mod context_menu;
pub(crate) mod menus;
pub(crate) mod modal;
mod standard;

use super::Delivery;
use super::system::{
    Application, ContextMenu, ImeEvent, MainMenu, Modifiers, TextInputState, Window, WindowEvent,
};
use crate::{AppContext, WindowId};
use choscorui_compose::Runtime;
use choscorui_compose::view::{AnyView, DragRequest, Frame, VStack, ViewExt, ViewHost};
use choscorui_controls::ShortcutModifiers;
use choscorui_core::{
    AccessibleRequest, AnnouncementPriority, ColorRole, ColorScheme, CompositionEvent, CursorShape,
    DisplayList, DragFormat, DragOperation, DragOperations, MenuCommandId, NativeFrame, Point,
    PointerEvent, Rect, SemanticChange, SemanticEntry, Size, WindowCommand, WindowGeometry,
    WindowState,
};
use menus::{MenuBar, Menus};
use std::rc::Rc;

fn shortcut_modifiers(modifiers: Modifiers) -> ShortcutModifiers {
    ShortcutModifiers {
        shift: modifiers.shift,
        control: modifiers.control,
        option: modifiers.option,
        command: modifiers.command,
    }
}

fn is_press(event: &WindowEvent) -> bool {
    matches!(
        event,
        WindowEvent::CloseRequested
            | WindowEvent::Pointer {
                event: PointerEvent::Down { .. },
                ..
            }
    )
}

fn waits_for_modal(event: &WindowEvent) -> bool {
    matches!(
        event,
        WindowEvent::CloseRequested
            | WindowEvent::Pointer { .. }
            | WindowEvent::Key { .. }
            | WindowEvent::Gesture { .. }
            | WindowEvent::Text { .. }
            | WindowEvent::Ime(_)
            | WindowEvent::Drag(_)
    )
}

fn composition(event: ImeEvent) -> CompositionEvent {
    match event {
        ImeEvent::SetMarkedText {
            text,
            selected_utf16,
            replacement_utf16,
        } => CompositionEvent::Mark {
            text,
            selected_utf16,
            replacement_utf16,
        },
        ImeEvent::CommitText {
            text,
            replacement_utf16,
        } => CompositionEvent::Commit {
            text,
            replacement_utf16,
        },
        ImeEvent::Unmark => CompositionEvent::Unmark,
    }
}

pub trait NativeAccess {
    fn native_application(&self) -> &Application;
    fn native_window(&mut self, id: WindowId) -> Option<&mut Window>;
    fn native_menu(&self) -> Option<&MainMenu>;
    fn show_context_menu(
        &mut self,
        id: WindowId,
        menu: &ContextMenu,
        at: Point,
    ) -> Option<MenuCommandId>;
}

impl NativeAccess for AppContext {
    fn native_application(&self) -> &Application {
        &self.platform.application
    }

    fn native_window(&mut self, id: WindowId) -> Option<&mut Window> {
        self.windows
            .iter_mut()
            .find(|entry| entry.id == id)
            .map(|entry| &mut entry.native.window)
    }

    fn native_menu(&self) -> Option<&MainMenu> {
        let commands = self.commands.as_ref()?;
        commands.native.as_ref().map(|native| &native.menu)
    }

    fn show_context_menu(
        &mut self,
        id: WindowId,
        menu: &ContextMenu,
        at: Point,
    ) -> Option<MenuCommandId> {
        context_menu::show(self, id, menu, at)
    }
}

pub(crate) trait WindowChrome {
    fn is_drawn(&self, window: &Window) -> bool;
    fn pointer(&mut self, window: &Window, host: &ViewHost, event: PointerEvent) -> bool;
    fn set_active(&mut self, active: bool);
    fn sync(&self, window: &Window, host: &ViewHost) -> bool;
    fn paint(&self, window: &Window, host: &ViewHost, list: &mut DisplayList);
    fn cursor(&self, shape: CursorShape) -> CursorShape;
}

pub(crate) trait Accessible {
    fn set_active(&self, active: bool);
    fn perform_actions(&self, host: &mut ViewHost);
    fn announce(&self, text: &str, priority: AnnouncementPriority);
    fn publish(&self, snapshot: &[SemanticEntry]);
}

pub(super) fn perform(requests: Vec<AccessibleRequest>, host: &mut ViewHost) {
    for request in requests {
        match request.part {
            Some(part) => host.perform_part(request.node, part, request.action),
            None => host.perform(request.node, request.action, request.value.as_deref()),
        };
    }
}

pub(crate) type AddAccessible = dyn Fn(&Window) -> Box<dyn Accessible>;
pub(crate) type Accessibility = Option<Rc<AddAccessible>>;

pub(crate) struct NativeWindow {
    window: Window,
    accessible: Option<Box<dyn Accessible>>,
    chrome: Option<Box<dyn WindowChrome>>,
    menu_bar: Option<MenuBar>,
    waiting: Vec<WindowEvent>,
    drop_formats: Vec<DragFormat>,
}

impl NativeWindow {
    pub(super) fn new(window: Window, accessibility: &Accessibility) -> Self {
        let accessible = accessibility.as_ref().map(|add| add(&window));
        Self {
            window,
            accessible,
            chrome: None,
            menu_bar: None,
            waiting: Vec::new(),
            drop_formats: Vec::new(),
        }
    }

    pub(super) fn compose(
        &mut self,
        menus: &Menus,
        runtime: &Runtime,
        title_bar: impl FnOnce(&Window) -> Option<(Box<dyn WindowChrome>, AnyView)>,
        content: AnyView,
    ) -> AnyView {
        let (menu_bar, menu) = menus.bar(runtime);
        let (chrome, title) = title_bar(&self.window).unzip();
        self.menu_bar = Some(menu_bar);
        self.chrome = chrome;
        if title.is_none() && menu.is_none() {
            return content;
        }
        let fill = Frame::new()
            .max_width(f64::INFINITY)
            .max_height(f64::INFINITY);
        let view = VStack::new((title, menu, content.frame(fill)))
            .spacing(0.0)
            .frame(fill);
        AnyView::new(view)
    }

    pub(crate) fn content_size(&self) -> Size {
        self.window.content_size()
    }

    pub(crate) fn show(&mut self) {
        self.window.show();
    }

    pub(crate) fn deliver(&mut self, host: &mut ViewHost, blocked: bool) -> Delivery {
        let mut delivery = Delivery::default();
        let mut events = std::mem::take(&mut self.waiting);
        events.extend(self.window.take_events());
        for event in events {
            if blocked && waits_for_modal(&event) {
                delivery.blocked |= is_press(&event);
                continue;
            }
            match event {
                WindowEvent::CloseRequested => delivery.close_requested = true,
                WindowEvent::Closing => delivery.closed = true,
                WindowEvent::Focused(focused) => {
                    if !focused {
                        host.cancel_interaction();
                    }
                    if let Some(accessible) = &self.accessible {
                        accessible.set_active(focused);
                    }
                    if let Some(chrome) = &mut self.chrome {
                        chrome.set_active(focused);
                    }
                    delivery.focused = focused;
                }
                WindowEvent::Resized { size, .. } => host.resize(size),
                WindowEvent::Pointer {
                    event,
                    modifiers,
                    details,
                } => {
                    let framed = (self.chrome.as_mut())
                        .is_some_and(|chrome| chrome.pointer(&self.window, host, event));
                    if !framed {
                        host.pointer_with(event, shortcut_modifiers(modifiers), details);
                    }
                }
                WindowEvent::Key { event, modifiers } => {
                    let modifiers = shortcut_modifiers(modifiers);
                    let used = (self.menu_bar.as_ref())
                        .is_some_and(|menu_bar| menu_bar.key(host, event, modifiers));
                    if !used {
                        host.key(event, modifiers);
                    }
                }
                WindowEvent::Gesture { event, modifiers } => {
                    host.gesture(event, shortcut_modifiers(modifiers));
                }
                WindowEvent::Text { text } => {
                    host.text(&text);
                }
                WindowEvent::Ime(event) => {
                    host.composition(composition(event));
                }
                WindowEvent::Occluded(occluded) => host.set_window_visible(!occluded),
                WindowEvent::Drag(event) => {
                    host.drag(event);
                }
                WindowEvent::DragEnded(operation) => host.drag_ended(operation),
                WindowEvent::ScaleChanged { .. } => {}
            }
        }
        self.sync_drops(host);
        delivery.drag_failed = self.start_drag(host);
        if let Some(accessible) = &self.accessible {
            accessible.perform_actions(host);
        }
        if let Some(chrome) = &self.chrome {
            delivery.close_requested |= chrome.sync(&self.window, host);
        }
        let input = host.text_input();
        let active = input.is_some();
        let input = input.unwrap_or_default();
        self.window.set_text_input_state(TextInputState {
            active,
            text: input.text,
            selected_utf16: input.selected_utf16,
            marked_utf16: input.marked_utf16,
            caret: input.caret,
            secure: input.secure,
            captures_keys: host.captures_keys(),
        });
        delivery
    }

    fn sync_drops(&mut self, host: &ViewHost) {
        let formats = host.drop_formats();
        if formats != self.drop_formats {
            let operations = if formats.is_empty() {
                DragOperations::NONE
            } else {
                DragOperations::ALL
            };
            let _ = self.window.accept_drops(&formats, operations);
            self.drop_formats = formats;
        }
        if !self.drop_formats.is_empty() {
            self.window.set_drop_regions(host.drop_regions());
        }
    }

    fn start_drag(&self, host: &mut ViewHost) -> Option<String> {
        let DragRequest { items, frame, .. } = host.take_drag_request()?;
        let preview = self.window.capture_region(frame).ok();
        let started = self
            .window
            .begin_drag(&items, DragOperations::ALL, preview.as_ref());
        let error = started.err()?;
        host.drag_ended(DragOperation::None);
        Some(error.to_string())
    }

    pub(crate) fn title(&self) -> String {
        self.window.title()
    }

    pub(crate) fn set_title(&self, title: &str) {
        let _ = self.window.set_title(title);
    }

    pub(crate) fn set_color_scheme(&self, scheme: ColorScheme) {
        super::set_title_bar_scheme(&self.window, scheme);
    }

    pub(crate) fn paint(&self, host: &mut ViewHost) -> DisplayList {
        let mut list = DisplayList::new();
        let drawn = (self.chrome.as_ref()).filter(|chrome| chrome.is_drawn(&self.window));
        if let Some(chrome) = drawn {
            chrome.paint(&self.window, host, &mut list);
        } else {
            let bounds = Rect::new(Point::new(0.0, 0.0), self.window.content_size());
            let background = host.themes().application().color(ColorRole::Background);
            list.fill_rect(bounds, background);
        }
        host.paint_into(&mut list);
        list
    }

    pub(crate) fn present(&self, list: DisplayList) {
        self.window.set_display_list(list);
    }

    pub(crate) fn set_native_views(&self, _frames: &[NativeFrame]) {}

    pub(crate) fn set_cursor(&self, shape: CursorShape) {
        let shape = match &self.chrome {
            Some(chrome) => chrome.cursor(shape),
            None => shape,
        };
        let _ = self.window.set_cursor(shape);
    }

    pub(crate) fn announce(
        &self,
        text: &str,
        priority: AnnouncementPriority,
    ) -> Result<(), String> {
        if let Some(accessible) = &self.accessible {
            accessible.announce(text, priority);
        }
        Ok(())
    }

    pub(crate) fn publish(
        &self,
        snapshot: &[SemanticEntry],
        _changes: &[SemanticChange],
    ) -> Result<(), String> {
        if let Some(accessible) = &self.accessible {
            accessible.publish(snapshot);
        }
        Ok(())
    }

    pub(crate) fn geometry(&self) -> WindowGeometry {
        self.window.geometry()
    }

    pub(crate) fn set_geometry(&mut self, geometry: &WindowGeometry) {
        let _ = self.window.set_geometry(geometry);
    }

    pub(crate) fn state(&self) -> WindowState {
        self.window.state()
    }

    pub(crate) fn attach(&self, child: &Self) {
        self.window.attach(&child.window);
    }

    pub(crate) fn run(&mut self, command: &WindowCommand) -> Result<(), String> {
        self.window.run(command).map_err(|error| error.to_string())
    }

    pub(crate) fn close(&mut self) {
        self.accessible = None;
        self.window.close();
    }
}

pub(crate) struct NativeMenu {
    pub(super) menu: MainMenu,
}

impl NativeMenu {
    pub(crate) fn take_activations(&self) -> Vec<MenuCommandId> {
        self.menu.take_activations()
    }

    pub(crate) fn perform(&self, command: MenuCommandId) -> bool {
        self.menu.perform_action(command).unwrap_or(false)
    }
}
