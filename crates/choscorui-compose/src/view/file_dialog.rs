use super::env::Env;
use super::host::Cx;
use super::modifier::Modifier;
use super::state::Binding;
use crate::reactive::Runtime;
use choscorui_core::{FileDialogRequest, ServiceError};
use std::path::PathBuf;
use std::rc::Rc;

pub(crate) type DialogResult = Rc<dyn Fn(Result<Vec<PathBuf>, ServiceError>)>;

pub(crate) fn modifier(
    presented: Binding<bool>,
    request: FileDialogRequest,
    done: DialogResult,
) -> Modifier {
    Modifier::FileDialog(presented, request, done)
}

pub(super) fn mount(
    cx: &mut Cx<'_>,
    env: &Env,
    presented: Binding<bool>,
    request: FileDialogRequest,
    done: DialogResult,
) {
    let services = env.services().clone();
    cx.react(move |_| {
        if !presented.try_get().unwrap_or(false) {
            return;
        }
        Runtime::untracked(|| {
            let result = services.choose_files(&request);
            presented.set(false);
            done(result);
        });
    });
}
