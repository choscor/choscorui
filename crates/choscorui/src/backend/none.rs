use super::Delivery;
use crate::{AppError, Waker};
use choscorui_compose::Runtime;
use choscorui_compose::view::{AnyView, ViewHost};
use choscorui_controls::{EstimatedText, TextMeasure};
use choscorui_core::{
    AnnouncementPriority, BackendCapabilities, ColorScheme, CursorShape, DisplayList, Feedback,
    MenuBarModel, MenuCommandId, MenuError, MenuRole, NativeFrame, NoFeedback, Point, Rect,
    SemanticChange, SemanticEntry, Services, Size, Support, WindowCommand, WindowGeometry,
    WindowOptions, WindowState,
};
use std::rc::Rc;
use std::time::Duration;

pub mod platform {}

pub(crate) fn capabilities() -> BackendCapabilities {
    BackendCapabilities::none("headless")
}

pub(crate) fn window_support() -> Support {
    capabilities().multiple_windows
}

pub(crate) struct Platform;

impl Platform {
    pub(crate) fn new(_id: Option<&str>) -> Result<Self, AppError> {
        Ok(Self)
    }

    pub(crate) fn attach(
        &self,
        _runtime: &choscorui_compose::Runtime,
        _env: &choscorui_compose::view::Env,
        _tokens: &choscorui_compose::view::Live<choscorui_core::DesignTokens>,
    ) {
    }

    pub(crate) fn text(&self) -> Rc<dyn TextMeasure> {
        Rc::new(EstimatedText)
    }

    pub(crate) fn feedback(&self) -> Rc<dyn Feedback> {
        Rc::new(NoFeedback)
    }

    pub(crate) fn services(&self) -> Services {
        Services::none()
    }

    pub(crate) fn open_window(&self, options: &WindowOptions) -> Result<NativeWindow, AppError> {
        if !options.is_valid() {
            return Err(AppError::InvalidWindowOptions);
        }
        let size = Size::new(options.width(), options.height());
        Ok(NativeWindow {
            title: options.title().to_owned(),
            state: WindowState {
                frame: Rect::new(Point::new(0.0, 0.0), size),
                content: size,
                scale: 1.0,
                ..WindowState::default()
            },
            cursor: CursorShape::Arrow,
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
        Ok(NativeMenu { model })
    }

    pub(crate) fn wait(&self, timeout: Duration) -> Result<(), AppError> {
        std::thread::sleep(timeout);
        Ok(())
    }

    pub(crate) fn waker(&self) -> Waker {
        Waker::new(|| {})
    }

    pub(crate) fn activate(&self) {}

    pub(crate) fn perform_role(&self, _role: MenuRole) {}
}

pub(crate) struct NativeWindow {
    title: String,
    state: WindowState,
    cursor: CursorShape,
}

impl NativeWindow {
    pub(crate) fn content_size(&self) -> Size {
        self.state.content
    }

    pub(crate) fn show(&mut self) {
        self.state.visible = true;
    }

    pub(crate) fn deliver(&mut self, _host: &mut ViewHost, _blocked: bool) -> Delivery {
        Delivery::default()
    }

    pub(crate) fn title(&self) -> String {
        self.title.clone()
    }

    pub(crate) fn set_title(&mut self, title: &str) {
        title.clone_into(&mut self.title);
    }

    pub(crate) fn paint(&self, host: &mut ViewHost) -> DisplayList {
        host.paint()
    }

    pub(crate) fn set_color_scheme(&self, _scheme: ColorScheme) {}

    pub(crate) fn present(&self, _list: DisplayList) {}

    pub(crate) fn set_native_views(&self, _frames: &[NativeFrame]) {}

    pub(crate) fn set_cursor(&mut self, shape: CursorShape) {
        self.cursor = shape;
    }

    pub(crate) fn announce(
        &self,
        _text: &str,
        _priority: AnnouncementPriority,
    ) -> Result<(), String> {
        Ok(())
    }

    pub(crate) fn publish(
        &self,
        _snapshot: &[SemanticEntry],
        _changes: &[SemanticChange],
    ) -> Result<(), String> {
        Ok(())
    }

    pub(crate) fn geometry(&self) -> WindowGeometry {
        WindowGeometry {
            frame: self.state.frame,
            zoomed: self.state.zoomed,
            full_screen: self.state.full_screen,
        }
    }

    pub(crate) fn set_geometry(&mut self, geometry: &WindowGeometry) {
        self.state.frame = geometry.frame;
        self.state.content = geometry.frame.size;
        self.state.zoomed = geometry.zoomed;
        self.state.full_screen = geometry.full_screen;
    }

    pub(crate) fn state(&self) -> WindowState {
        self.state.clone()
    }

    pub(crate) fn attach(&self, _child: &Self) {}

    pub(crate) fn run(&mut self, command: &WindowCommand) -> Result<(), String> {
        let state = &mut self.state;
        match command {
            WindowCommand::SetFrame(frame) => {
                state.frame = *frame;
                state.content = frame.size;
            }
            WindowCommand::SetContentSize(size) => {
                state.frame.size = *size;
                state.content = *size;
            }
            WindowCommand::Show | WindowCommand::Focus => state.visible = true,
            WindowCommand::Hide => state.visible = false,
            WindowCommand::Minimize => state.minimized = true,
            WindowCommand::Restore => state.minimized = false,
            WindowCommand::Zoom => state.zoomed = !state.zoomed,
            WindowCommand::SetFullScreen(full_screen) => state.full_screen = *full_screen,
            _ => {}
        }
        Ok(())
    }

    pub(crate) fn close(&mut self) {}
}

pub(crate) struct NativeMenu {
    model: MenuBarModel,
}

impl NativeMenu {
    pub(crate) fn take_activations(&self) -> Vec<MenuCommandId> {
        Vec::new()
    }

    pub(crate) fn perform(&self, command: MenuCommandId) -> bool {
        self.model.state(command).is_ok_and(|state| state.enabled)
    }
}
