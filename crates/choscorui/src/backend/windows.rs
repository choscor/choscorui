use super::desktop::menus::Menus;
use super::desktop::modal::Modal;
pub(crate) use super::desktop::{NativeMenu, NativeWindow};
use crate::{AppError, Waker};
use choscorui_compose::Runtime;
use choscorui_compose::view::{AnyView, Env, Live};
use choscorui_controls::{EstimatedText, ShapedText, TextMeasure};
use choscorui_core::{
    BackendCapabilities, ColorScheme, DesignTokens, Feedback, MenuBarModel, MenuError, MenuRole,
    Services, Support, WindowOptions,
};
use choscorui_windows::services::{self, NativeServices};
use choscorui_windows::{Application, Error, Window, WindowsTextShaper};
use std::rc::{Rc, Weak};
use std::time::Duration;

static SHAPER: WindowsTextShaper = WindowsTextShaper;

pub mod platform {
    pub use crate::backend::desktop::NativeAccess;
    pub use crate::backend::desktop::modal::{DrawnDialogs, ModalDriver, ModalTurn};
    pub use choscorui_core::{AlertButton, AlertResponse, AlertSpec, AlertStyle, DialogError};
    pub use choscorui_windows::*;
}

pub(crate) fn capabilities() -> BackendCapabilities {
    let base = choscorui_windows::capabilities();
    if base.multiple_windows.is_supported() {
        services::capabilities(base)
    } else {
        base
    }
}

pub(crate) fn window_support() -> Support {
    capabilities().multiple_windows
}

fn app_error(error: Error) -> AppError {
    match error {
        Error::InvalidSize | Error::InvalidTitle => AppError::InvalidWindowOptions,
        _ => AppError::Unavailable,
    }
}

struct Bell(Weak<Application>);

impl Feedback for Bell {
    fn beep(&self) {
        if let Some(application) = self.0.upgrade() {
            application.beep();
        }
    }
}

pub(super) fn set_title_bar_scheme(window: &Window, scheme: ColorScheme) {
    window.set_color_scheme(scheme);
}

pub(crate) struct Platform {
    pub(super) application: Rc<Application>,
    pub(super) modal: Rc<Modal>,
    services: Rc<NativeServices>,
    menus: Menus,
}

impl Platform {
    pub(crate) fn new(id: Option<&str>) -> Result<Self, AppError> {
        let application = Rc::new(Application::new().map_err(app_error)?);
        if let Some(id) = id {
            application.set_app_id(id);
        }
        let services = NativeServices::new(capabilities(), application.screen_source());
        let modal = Modal::new(application.clone(), None, Self::text_measure());
        Ok(Self {
            application,
            modal: Rc::new(modal),
            services: Rc::new(services),
            menus: Menus::default(),
        })
    }

    pub(crate) fn attach(&self, runtime: &Runtime, env: &Env, tokens: &Live<DesignTokens>) {
        self.modal.attach(runtime, env, tokens);
        self.menus.attach(env.app());
    }

    pub(crate) fn text(&self) -> Rc<dyn TextMeasure> {
        Self::text_measure()
    }

    fn text_measure() -> Rc<dyn TextMeasure> {
        if choscorui_windows::text_shaping_support().is_supported() {
            Rc::new(ShapedText::new(&SHAPER))
        } else {
            Rc::new(EstimatedText)
        }
    }

    pub(crate) fn feedback(&self) -> Rc<dyn Feedback> {
        Rc::new(Bell(Rc::downgrade(&self.application)))
    }

    pub(crate) fn services(&self) -> Services {
        Services::new(self.services.clone())
    }

    pub(crate) fn open_window(&self, options: &WindowOptions) -> Result<NativeWindow, AppError> {
        let window = self
            .application
            .create_window(options.clone())
            .map_err(app_error)?;
        Ok(NativeWindow::new(window, &None))
    }

    pub(crate) fn frame(
        &self,
        native: &mut NativeWindow,
        content: AnyView,
        runtime: &Runtime,
    ) -> AnyView {
        native.compose(&self.menus, runtime, |_| None, content)
    }

    pub(crate) fn install_menu(&self, model: MenuBarModel) -> Result<NativeMenu, MenuError> {
        let menu = self.application.install_main_menu(model)?;
        self.menus.install(menu.clone());
        Ok(NativeMenu { menu })
    }

    pub(crate) fn wait(&self, timeout: Duration) -> Result<(), AppError> {
        self.application
            .dispatch_next_event(timeout)
            .map(drop)
            .map_err(app_error)
    }

    pub(crate) fn waker(&self) -> Waker {
        let poster = self.application.poster();
        Waker::new(move || {
            let _ = poster.wake();
        })
    }

    pub(crate) fn activate(&self) {}

    pub(crate) fn perform_role(&self, role: MenuRole) {
        self.application.perform_role(role);
    }
}
