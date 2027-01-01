use super::configured::Configured;
use super::env::Env;
use super::host::{Cx, ViewError};
use super::state::{Binding, Live};
use super::text::TextContent;
use super::widgets::text;
use crate::reactive::Runtime;
use choscorui_controls::{ControlKind, Toast, ToastPosition, Toaster, Toasts};
use std::rc::Rc;

pub(crate) type MakeToast = Rc<dyn Fn(&Env) -> Toast>;

pub(crate) struct ToasterSpec {
    toasts: Toasts,
    position: ToastPosition,
    name: Live<TextContent>,
    close: Live<TextContent>,
}

impl ToasterSpec {
    pub(crate) fn new(
        position: ToastPosition,
        name: Live<TextContent>,
        close: Live<TextContent>,
    ) -> Self {
        Self {
            toasts: Toasts::new(),
            position,
            name,
            close,
        }
    }

    pub(crate) fn toasts(&self) -> Toasts {
        self.toasts.clone()
    }
}

impl Env {
    pub fn toasts(&self) -> Option<Toasts> {
        self.value::<Toasts>().cloned()
    }
}

pub(super) fn mount_toaster(cx: &mut Cx, env: &Env, spec: ToasterSpec) {
    let root = cx.inner.tree.root();
    let root_fragment = cx.inner.fragments.root_of(root);
    let fragment = cx.inner.fragments.child(root_fragment);
    let ToasterSpec {
        toasts,
        position,
        name,
        close,
    } = spec;
    let stack = Configured::custom(ControlKind::Toast, move |env| {
        Toaster::new(text(&name, env), toasts.clone(), text(&close, env)).with_position(position)
    });
    let mut stack_cx = Cx {
        inner: &mut *cx.inner,
        parent: root,
        fragment,
        scope: cx.scope,
        env: env.clone(),
    };
    stack_cx.mount(stack);
    cx.inner.on_dispose(
        cx.scope,
        Box::new(move |inner| {
            let nodes = inner.fragments.clear(fragment);
            inner.remove_nodes(&nodes);
        }),
    );
}

pub(super) fn post(cx: &mut Cx, env: &Env, presented: Binding<bool>, make: MakeToast) {
    let env = env.clone();
    cx.react(move |inner| {
        if !presented.try_get().unwrap_or(false) {
            return;
        }
        Runtime::untracked(|| {
            match env.toasts() {
                Some(toasts) => {
                    toasts.push(make(&env));
                }
                None => inner.report(ViewError::NoToaster),
            }
            presented.set(false);
        });
    });
}
