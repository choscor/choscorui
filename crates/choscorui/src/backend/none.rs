use super::Delivery;
use crate::AppError;
use choscorui_compose::Runtime;
use choscorui_compose::view::{AnyView, ViewHost};
use choscorui_controls::{EstimatedText, TextMeasure};
use choscorui_core::{
    AnnouncementPriority, BackendCapabilities, ColorScheme, CursorShape, DisplayList, Feedback,
    MenuBarModel, MenuCommandId, MenuError, MenuRole, NoFeedback, Point, Rect, SemanticChange,
    SemanticEntry, Services, Size, Support, WindowGeometry, WindowOptions,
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
        Ok(NativeWindow {
            title: options.title().to_owned(),
            frame: Rect::new(
                Point::new(0.0, 0.0),
                Size::new(options.width(), options.height()),
            ),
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

    pub(crate) fn activate(&self) {}

    pub(crate) fn perform_role(&self, _role: MenuRole) {}

    pub(crate) fn screens(&self) -> Vec<Rect> {
        Vec::new()
    }
}

pub(crate) struct NativeWindow {
    title: String,
    frame: Rect,
    cursor: CursorShape,
}

impl NativeWindow {
    pub(crate) fn content_size(&self) -> Size {
        self.frame.size
    }

    pub(crate) fn show(&mut self) {}

    pub(crate) fn deliver(&mut self, _host: &mut ViewHost) -> Delivery {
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
            frame: self.frame,
            zoomed: false,
            full_screen: false,
        }
    }

    pub(crate) fn set_geometry(&mut self, geometry: &WindowGeometry) {
        self.frame = geometry.frame;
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
