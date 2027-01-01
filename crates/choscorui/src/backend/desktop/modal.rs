use super::{Accessibility, NativeWindow};
use crate::backend::system::{Application, Error, Window};
use crate::{AppContext, WindowId};
use choscorui_compose::Runtime;
use choscorui_compose::view::{AlertDialog, Env, Live, ViewHost};
use choscorui_controls::{DialogButton, DialogButtonRole, Styles, TextMeasure};
use choscorui_core::{
    AlertRequest, AlertResponse, AlertSpec, DesignTokens, DialogError, Service, ServiceError, Size,
    WindowOptions,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

pub(crate) const IDLE_WAIT: Duration = Duration::from_millis(250);
const FRAME_WAIT: Duration = Duration::from_millis(16);
const ALERT_WIDTH: f64 = 512.0;

pub struct ModalTurn<'a> {
    pub host: &'a mut ViewHost,
    pub window: &'a Window,
    pub focused: bool,
}

pub type ModalDriver = Box<dyn FnMut(ModalTurn<'_>)>;

pub trait DrawnDialogs {
    fn show_alert(&mut self, spec: &AlertSpec) -> Result<AlertResponse, DialogError>;

    fn set_modal_driver(&mut self, driver: Option<ModalDriver>);
}

impl DrawnDialogs for AppContext {
    fn show_alert(&mut self, spec: &AlertSpec) -> Result<AlertResponse, DialogError> {
        let modal = self.platform.modal.clone();
        let parent = self
            .active()
            .and_then(|id| self.native(id))
            .map(|native| &native.window);
        modal.alert(spec, parent)
    }

    fn set_modal_driver(&mut self, driver: Option<ModalDriver>) {
        *self.platform.modal.driver.borrow_mut() = driver;
    }
}

impl AppContext {
    fn native(&self, id: WindowId) -> Option<&NativeWindow> {
        self.windows
            .iter()
            .find(|entry| entry.id == id)
            .map(|entry| &entry.native)
    }
}

pub(crate) fn alerts(
    modal: &Rc<Modal>,
) -> impl Fn(&AlertRequest) -> Result<usize, ServiceError> + use<> {
    let modal = Rc::downgrade(modal);
    move |request| {
        let failed = ServiceError::Failed(Service::Alerts);
        let modal = modal.upgrade().ok_or(failed.clone())?;
        let spec = AlertSpec::try_from(request).map_err(|_| ServiceError::InvalidText)?;
        match modal.alert(&spec, None) {
            Ok(AlertResponse::Button(index)) => Ok(index),
            _ => Err(failed),
        }
    }
}

pub(crate) struct Views {
    pub(crate) runtime: Runtime,
    env: Env,
    tokens: Live<DesignTokens>,
}

pub(crate) struct Modal {
    application: Rc<Application>,
    accessibility: Accessibility,
    text: Rc<dyn TextMeasure>,
    pub(crate) views: RefCell<Option<Views>>,
    driver: RefCell<Option<ModalDriver>>,
}

impl Modal {
    pub(crate) fn new(
        application: Rc<Application>,
        accessibility: Accessibility,
        text: Rc<dyn TextMeasure>,
    ) -> Self {
        Self {
            application,
            accessibility,
            text,
            views: RefCell::new(None),
            driver: RefCell::new(None),
        }
    }

    pub(crate) fn attach(&self, runtime: &Runtime, env: &Env, tokens: &Live<DesignTokens>) {
        *self.views.borrow_mut() = Some(Views {
            runtime: runtime.clone(),
            env: env.clone(),
            tokens: tokens.clone(),
        });
    }

    fn host(&self, size: Size) -> Option<ViewHost> {
        let views = self.views.borrow();
        let views = views.as_ref()?;
        let tokens = Runtime::untracked(|| views.tokens.get());
        let mut host = ViewHost::new(
            size,
            tokens,
            views.env.clone(),
            views.runtime.clone(),
            self.text.clone(),
        );
        host.set_key_convention(crate::capabilities().keyboard);
        host.set_accessibility(Runtime::untracked(|| views.env.system_appearance()).accessibility);
        Some(host)
    }

    fn tokens(&self) -> DesignTokens {
        self.views
            .borrow()
            .as_ref()
            .map_or_else(DesignTokens::light, |views| {
                Runtime::untracked(|| views.tokens.get())
            })
    }

    fn env(&self) -> Option<Env> {
        self.views.borrow().as_ref().map(|views| views.env.clone())
    }

    pub(crate) fn alert(
        &self,
        spec: &AlertSpec,
        parent: Option<&Window>,
    ) -> Result<AlertResponse, DialogError> {
        let env = self.env().ok_or(DialogError::Unavailable)?;
        let cancel = env.text("choscorui.cancel", &[]);
        let buttons: Vec<DialogButton> = spec
            .buttons()
            .iter()
            .enumerate()
            .map(|(index, button)| {
                let title = button.title();
                let role = if index == 0 {
                    DialogButtonRole::Accept
                } else if title == cancel || title.eq_ignore_ascii_case("cancel") {
                    DialogButtonRole::Reject
                } else {
                    DialogButtonRole::Other
                };
                DialogButton::new(title, role)
            })
            .collect();
        let detail = spec.detail().unwrap_or_default().to_owned();
        let measured =
            choscorui_controls::AlertDialog::new(spec.message(), detail.clone(), buttons.clone());
        let size = measured.measure(
            Size::new(ALERT_WIDTH, f64::from(u16::MAX)),
            &Styles::new(),
            &self.tokens(),
            &*self.text,
        );
        let response: Rc<Cell<Option<AlertResponse>>> = Rc::default();
        let (chosen, dismissed) = (response.clone(), response.clone());
        let view = AlertDialog::window(spec.message().to_owned(), detail, buttons)
            .on_item(move |index| chosen.set(Some(AlertResponse::Button(index))))
            .on_dismiss(move || dismissed.set(Some(AlertResponse::Cancelled)));
        let options =
            WindowOptions::new(spec.message(), size.width, size.height).minimum_size(size);
        self.run(&options, parent, view, || response.get())
            .map(|answer| answer.unwrap_or(AlertResponse::Cancelled))
            .map_err(|_| DialogError::Unavailable)
    }

    pub(crate) fn run<T>(
        &self,
        options: &WindowOptions,
        parent: Option<&Window>,
        view: impl choscorui_compose::view::View,
        result: impl Fn() -> Option<T>,
    ) -> Result<Option<T>, Error> {
        let window = self.application.create_window(options.clone())?;
        if let Some(parent) = parent {
            window.set_modal_parent(parent);
        }
        let mut native = NativeWindow::new(window, &self.accessibility);
        let Some(mut host) = self.host(native.content_size()) else {
            native.close();
            return Err(Error::Closed);
        };
        host.mount(view);
        host.layout();
        host.focus_next(false);
        let session = self.application.begin_modal(&native.window);
        native.show();
        let started = Instant::now();
        let outcome = loop {
            if let Some(value) = result() {
                break Ok(Some(value));
            }
            host.advance(started.elapsed().as_secs_f64());
            if host.needs_frame() {
                host.layout();
                native.present(native.paint(&mut host));
                native.set_cursor(host.cursor());
            }
            for error in host.take_errors() {
                if let Some(env) = self.env() {
                    env.log().error("choscorui.view", &error.to_string());
                }
            }
            let wait = if host.needs_frame() {
                FRAME_WAIT
            } else {
                host.next_deadline().map_or(IDLE_WAIT, |deadline| {
                    let left = deadline - started.elapsed().as_secs_f64();
                    IDLE_WAIT.min(Duration::from_secs_f64(left.max(0.0)))
                })
            };
            if let Err(error) = self.application.dispatch_next_event(wait) {
                break Err(error);
            }
            let delivery = native.deliver(&mut host, false);
            if delivery.closed || delivery.close_requested {
                break Ok(result());
            }
            if let Some(driver) = self.driver.borrow_mut().as_mut() {
                driver(ModalTurn {
                    host: &mut host,
                    window: &native.window,
                    focused: native.window.is_focused(),
                });
            }
        };
        drop(session);
        native.close();
        outcome
    }
}
