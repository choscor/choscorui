use super::NativeWindow;
use crate::{AppContext, WindowId};
use choscorui_compose::Runtime;
use choscorui_compose::view::{
    AlertDialog, Binding, Env, FileDialog, Frame, Live, ViewExt, ViewHost,
};
use choscorui_controls::{DialogButton, DialogButtonRole, FileDialogOutcome, Styles, TextMeasure};
use choscorui_core::{
    AlertResponse, AlertSpec, ColorRole, DesignTokens, DialogError, FileDialogRequest,
    ServiceError, Size, WindowOptions,
};
use choscorui_linux::atspi::Bridge;
use choscorui_linux::services::{FileChooserRequest, FileDialogResponse};
use choscorui_linux::{Application, Window};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

const IDLE_WAIT: Duration = Duration::from_millis(250);
const FRAME_WAIT: Duration = Duration::from_millis(16);
const ALERT_WIDTH: f64 = 512.0;
const FILE_DIALOG_SIZE: Size = Size::new(640.0, 480.0);
const FILE_DIALOG_MINIMUM: Size = Size::new(480.0, 360.0);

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

struct Views {
    runtime: Runtime,
    env: Env,
    tokens: Live<DesignTokens>,
}

pub(crate) struct Modal {
    application: Rc<Application>,
    accessibility: Option<Rc<Bridge>>,
    text: Rc<dyn TextMeasure>,
    views: RefCell<Option<Views>>,
    driver: RefCell<Option<ModalDriver>>,
}

impl Modal {
    pub(crate) fn new(
        application: Rc<Application>,
        accessibility: Option<Rc<Bridge>>,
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

    fn alert(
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
            .map_err(|error| match error {
                choscorui_linux::Error::WrongThread => DialogError::WrongThread,
                _ => DialogError::Unavailable,
            })
    }

    pub(crate) fn file_dialog(
        &self,
        request: &FileChooserRequest,
    ) -> Result<FileDialogResponse, ServiceError> {
        let failed = || ServiceError::Failed(choscorui_core::Service::FileDialogs);
        let directory = request
            .current_folder
            .clone()
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from("/"));
        let core = FileDialogRequest {
            kind: request.kind,
            title: request.title.clone(),
            allowed_types: request.extensions.clone(),
            suggested_name: request.current_name.clone(),
            folder: None,
            confirm: None,
        };
        let outcome = self
            .views
            .borrow()
            .as_ref()
            .ok_or_else(failed)?
            .runtime
            .property(None::<FileDialogOutcome>);
        let (read, write) = (outcome.clone(), outcome.clone());
        let binding = Binding::new(move || read.get(), move |value| write.set(value));
        let prompt = request.accept_label.clone();
        let view = FileDialog::new(core, directory, binding)
            .with(move |dialog| match &prompt {
                Some(prompt) => dialog.with_prompt(prompt.clone()),
                None => dialog,
            })
            .frame(
                Frame::new()
                    .max_width(f64::INFINITY)
                    .max_height(f64::INFINITY),
            )
            .background(ColorRole::Background);
        let title = request.title.clone().unwrap_or_default();
        let options = WindowOptions::new(title, FILE_DIALOG_SIZE.width, FILE_DIALOG_SIZE.height)
            .minimum_size(FILE_DIALOG_MINIMUM);
        let outcome = self
            .run(&options, None, view, || {
                Runtime::untracked(|| outcome.get())
            })
            .map_err(|_| failed())?;
        Ok(match outcome {
            Some(FileDialogOutcome::Selected(paths)) => FileDialogResponse::Selected(paths),
            Some(FileDialogOutcome::Cancelled) | None => FileDialogResponse::Cancelled,
        })
    }

    fn run<T>(
        &self,
        options: &WindowOptions,
        parent: Option<&Window>,
        view: impl choscorui_compose::view::View,
        result: impl Fn() -> Option<T>,
    ) -> Result<Option<T>, choscorui_linux::Error> {
        let window = self.application.create_window(options.clone())?;
        if let Some(parent) = parent {
            window.set_modal_parent(parent);
        }
        let accessible = self
            .accessibility
            .as_ref()
            .map(|bridge| bridge.add_window(&window));
        let mut native = NativeWindow {
            window,
            accessible,
            chrome: None,
            waiting: Vec::new(),
            drop_formats: Vec::new(),
        };
        let Some(mut host) = self.host(native.content_size()) else {
            native.close();
            return Err(choscorui_linux::Error::Closed);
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

pub(crate) fn file_dialog_fallback(
    modal: &Rc<Modal>,
) -> choscorui_linux::services::FileDialogFallback {
    let modal = Rc::downgrade(modal);
    Box::new(move |request| match modal.upgrade() {
        Some(modal) => modal.file_dialog(request),
        None => Err(ServiceError::Failed(choscorui_core::Service::FileDialogs)),
    })
}

pub(crate) fn alert_presenter(modal: &Rc<Modal>) -> choscorui_linux::services::AlertPresenter {
    let modal = Rc::downgrade(modal);
    Box::new(move |request| {
        let failed = ServiceError::Failed(choscorui_core::Service::Alerts);
        let modal = modal.upgrade().ok_or(failed.clone())?;
        let spec = AlertSpec::try_from(request).map_err(|_| ServiceError::InvalidText)?;
        match modal.alert(&spec, None) {
            Ok(AlertResponse::Button(index)) => Ok(index),
            _ => Err(failed),
        }
    })
}

pub(crate) fn portal_session(
    application: &Rc<Application>,
) -> choscorui_linux::services::PortalSessionFactory {
    let application = Rc::clone(application);
    Box::new(move || {
        let application = Rc::clone(&application);
        let blocked = application.block_windows();
        Box::new(move || {
            let _ = &blocked;
            application
                .dispatch_next_event(IDLE_WAIT)
                .map(drop)
                .map_err(|error| choscorui_linux::dbus::Error::Io(error.to_string()))
        })
    })
}
