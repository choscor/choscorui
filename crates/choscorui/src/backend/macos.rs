use super::Delivery;
use crate::{AppContext, AppError, Waker, WindowId};
use choscorui_compose::Runtime;
use choscorui_compose::view::{AnyView, DragRequest, ViewHost};
use choscorui_controls::{ShapedText, ShortcutModifiers, TextMeasure};
use choscorui_core::{
    AnnouncementPriority, BackendCapabilities, ColorScheme, CompositionEvent, CursorShape,
    DisplayList, DragFormat, DragOperation, DragOperations, Feedback, MenuBarModel, MenuCommandId,
    MenuError, MenuRole, NativeFrame, PointerEvent, SemanticChange, SemanticEntry, Services, Size,
    Support, WindowCommand, WindowGeometry, WindowOptions, WindowState,
};
use choscorui_macos::{
    Application, CoreTextShaper, Error, ImeEvent, MainMenu, Modifiers, NativeServices,
    SystemFeedback, TextInputState, Window, WindowEvent,
};
use std::rc::Rc;
use std::time::Duration;

static SHAPER: CoreTextShaper = CoreTextShaper;

pub mod platform {
    pub use super::NativeAccess;
    pub use choscorui_macos::*;
}

pub trait NativeAccess {
    fn native_application(&self) -> &Application;
    fn native_window(&mut self, id: WindowId) -> Option<&mut Window>;
    fn native_menu(&self) -> Option<&MainMenu>;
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
}

pub(crate) fn capabilities() -> BackendCapabilities {
    choscorui_macos::capabilities()
}

pub(crate) fn window_support() -> Support {
    Support::Supported
}

fn app_error(error: Error) -> AppError {
    match error {
        Error::WrongThread => AppError::WrongThread,
        Error::InvalidSize | Error::InvalidTitle => AppError::InvalidWindowOptions,
        _ => AppError::Unavailable,
    }
}

pub(crate) struct Platform {
    application: Application,
}

impl Platform {
    pub(crate) fn new(_id: Option<&str>) -> Result<Self, AppError> {
        Ok(Self {
            application: Application::new().map_err(app_error)?,
        })
    }

    pub(crate) fn attach(
        &self,
        _runtime: &choscorui_compose::Runtime,
        _env: &choscorui_compose::view::Env,
        _tokens: &choscorui_compose::view::Live<choscorui_core::DesignTokens>,
    ) {
    }

    pub(crate) fn text(&self) -> Rc<dyn TextMeasure> {
        Rc::new(ShapedText::new(&SHAPER))
    }

    pub(crate) fn feedback(&self) -> Rc<dyn Feedback> {
        Rc::new(SystemFeedback)
    }

    pub(crate) fn services(&self) -> Services {
        Services::new(Rc::new(NativeServices::default()))
    }

    pub(crate) fn open_window(&self, options: &WindowOptions) -> Result<NativeWindow, AppError> {
        let window = self
            .application
            .create_window(options.clone())
            .map_err(app_error)?;
        Ok(NativeWindow {
            window,
            drop_formats: Vec::new(),
        })
    }

    pub(crate) fn frame(
        &self,
        _native: &mut NativeWindow,
        content: AnyView,
        _runtime: &Runtime,
    ) -> AnyView {
        content
    }

    pub(crate) fn install_menu(&self, model: MenuBarModel) -> Result<NativeMenu, MenuError> {
        Ok(NativeMenu {
            menu: self.application.install_main_menu(model)?,
        })
    }

    pub(crate) fn wait(&self, timeout: Duration) -> Result<(), AppError> {
        self.application.dispatch_next_event(timeout);
        Ok(())
    }

    pub(crate) fn waker(&self) -> Waker {
        let poster = self.application.poster();
        Waker::new(move || {
            let _ = poster.wake();
        })
    }

    pub(crate) fn activate(&self) {
        self.application.activate();
    }

    pub(crate) fn perform_role(&self, role: MenuRole) {
        self.application.perform_role(role);
    }
}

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
            | WindowEvent::Menu(_)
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

pub(crate) struct NativeWindow {
    window: Window,
    drop_formats: Vec<DragFormat>,
}

impl NativeWindow {
    pub(crate) fn content_size(&self) -> Size {
        self.window.content_size()
    }

    pub(crate) fn show(&mut self) {
        self.window.show();
    }

    pub(crate) fn deliver(&mut self, host: &mut ViewHost, blocked: bool) -> Delivery {
        let mut delivery = Delivery::default();
        for event in self.window.take_events() {
            if blocked && waits_for_modal(&event) {
                delivery.blocked |= is_press(&event);
                continue;
            }
            match event {
                WindowEvent::CloseRequested => delivery.close_requested = true,
                WindowEvent::Closing => delivery.closed = true,
                WindowEvent::Menu(role) => {
                    host.choose_role(role);
                }
                WindowEvent::Focused(focused) => {
                    if !focused {
                        host.cancel_interaction();
                    }
                    delivery.focused = focused;
                }
                WindowEvent::Resized { size, .. } => host.resize(size),
                WindowEvent::Pointer {
                    event,
                    modifiers,
                    details,
                } => {
                    host.pointer_with(event, shortcut_modifiers(modifiers), details);
                }
                WindowEvent::Key { event, modifiers } => {
                    host.key(event, shortcut_modifiers(modifiers));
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
                _ => {}
            }
        }
        self.sync_drops(host);
        delivery.drag_failed = self.start_drag(host);
        for request in self.window.take_accessibility_actions() {
            match request.part {
                Some(part) => host.perform_part(request.node, part, request.action),
                None => host.perform(request.node, request.action, request.value.as_deref()),
            };
        }
        let input = host.text_input().unwrap_or_default();
        self.window.set_text_input_state(TextInputState {
            selected_utf16: input.selected_utf16,
            marked_utf16: input.marked_utf16,
            caret: input.caret,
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
        let DragRequest {
            items,
            position,
            frame,
        } = host.take_drag_request()?;
        let preview = self.window.capture_region(frame).ok();
        let started = self.window.begin_drag(
            &items,
            DragOperations::ALL,
            position,
            preview.as_ref().map(|image| (image, frame)),
        );
        let error = started.err()?;
        host.drag_ended(DragOperation::None);
        Some(format!("{error:?}"))
    }

    pub(crate) fn title(&self) -> String {
        self.window.title()
    }

    pub(crate) fn set_title(&self, title: &str) {
        let _ = self.window.set_title(title);
    }

    pub(crate) fn paint(&self, host: &mut ViewHost) -> DisplayList {
        host.paint()
    }

    pub(crate) fn set_color_scheme(&self, scheme: ColorScheme) {
        let _ = self.window.set_color_scheme(scheme);
    }

    pub(crate) fn present(&self, list: DisplayList) {
        self.window.set_display_list(list);
    }

    pub(crate) fn set_native_views(&self, frames: &[NativeFrame]) {
        let _ = self.window.set_native_views(frames);
    }

    pub(crate) fn set_cursor(&self, shape: CursorShape) {
        let _ = self.window.set_cursor(shape);
    }

    pub(crate) fn announce(
        &self,
        text: &str,
        priority: AnnouncementPriority,
    ) -> Result<(), String> {
        self.window
            .announce(text, priority)
            .map_err(|error| error.to_string())
    }

    pub(crate) fn publish(
        &self,
        snapshot: &[SemanticEntry],
        changes: &[SemanticChange],
    ) -> Result<(), String> {
        self.window
            .set_accessibility(snapshot, changes)
            .map_err(|error| error.to_string())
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
        self.window.close();
    }
}

pub(crate) struct NativeMenu {
    menu: MainMenu,
}

impl NativeMenu {
    pub(crate) fn take_activations(&self) -> Vec<MenuCommandId> {
        self.menu.take_activations()
    }

    pub(crate) fn perform(&self, command: MenuCommandId) -> bool {
        self.menu.perform_action(command).unwrap_or(false)
    }
}
