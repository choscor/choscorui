use crate::backend::desktop::modal::Modal;
use choscorui_compose::Runtime;
use choscorui_compose::view::{Binding, FileDialog, Frame, ViewExt};
use choscorui_controls::FileDialogOutcome;
use choscorui_core::{ColorRole, FileDialogRequest, ServiceError, Size, WindowOptions};
use choscorui_linux::services::{FileChooserRequest, FileDialogFallback, FileDialogResponse};
use std::path::PathBuf;
use std::rc::Rc;

const SIZE: Size = Size::new(640.0, 480.0);
const MINIMUM: Size = Size::new(480.0, 360.0);

pub(crate) fn fallback(modal: &Rc<Modal>) -> FileDialogFallback {
    let modal = Rc::downgrade(modal);
    Box::new(move |request| match modal.upgrade() {
        Some(modal) => file_dialog(&modal, request),
        None => Err(ServiceError::Failed(choscorui_core::Service::FileDialogs)),
    })
}

fn file_dialog(
    modal: &Modal,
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
    let outcome = modal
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
    let options = WindowOptions::new(title, SIZE.width, SIZE.height).minimum_size(MINIMUM);
    let outcome = modal
        .run(&options, None, view, || {
            Runtime::untracked(|| outcome.get())
        })
        .map_err(|_| failed())?;
    Ok(match outcome {
        Some(FileDialogOutcome::Selected(paths)) => FileDialogResponse::Selected(paths),
        Some(FileDialogOutcome::Cancelled) | None => FileDialogResponse::Cancelled,
    })
}
