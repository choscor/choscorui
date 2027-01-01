use super::View;
use super::control::{ControlView, SharedNotes};
use super::control_ref::{ControlRef, Shared};
use super::env::Env;
use super::host::{Cx, Inner};
use super::limits::{Limits, SharedLimits};
use super::state::{Binding, IntoLive, Live};
use crate::reactive::Runtime;
use choscorui_controls::{CommandId, ControlKind, ControlMessage, ControlValue, CustomControl};
use choscorui_core::{Dirty, NodeId};
use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

type Build<C> = Rc<dyn Fn(&Env) -> Result<C, String>>;
type Change<C> = Rc<dyn Fn(C, &Env) -> C>;
type Handler = Rc<dyn Fn(&ControlMessage)>;
type Update<C> = Rc<dyn Fn(&mut C, &Env)>;
type Wrap<C> = Rc<dyn Fn(C, &Env) -> Box<dyn CustomControl>>;
type Mounted = Box<dyn FnOnce(&mut Cx, NodeId)>;

struct Sharing<C> {
    references: RefCell<Vec<ControlRef<C>>>,
    updates: RefCell<Vec<Update<C>>>,
}

impl<C: CustomControl + 'static> Sharing<C> {
    fn wrap(self: &Rc<Self>) -> Wrap<C> {
        let sharing = self.clone();
        Rc::new(move |control, env| {
            let control = Rc::new(RefCell::new(control));
            Runtime::untracked(|| {
                for update in sharing.updates.borrow().iter() {
                    update(&mut control.borrow_mut(), env);
                }
            });
            for reference in sharing.references.borrow().iter() {
                reference.set(control.clone());
            }
            Box::new(Shared::new(control))
        })
    }

    fn own(&self) -> ControlRef<C> {
        self.references.borrow()[0].clone()
    }
}

fn react_update<C: 'static>(
    cx: &mut Cx,
    node: NodeId,
    reference: ControlRef<C>,
    update: Update<C>,
) {
    let env = cx.env().clone();
    cx.react(move |inner: &mut Inner| {
        let Some(control) = reference.get() else {
            return;
        };
        let Ok(mut control) = control.try_borrow_mut() else {
            return;
        };
        update(&mut control, &env);
        inner.touch(node, Dirty::LAYOUT.with(Dirty::SEMANTICS));
    });
}

pub struct Configured<C> {
    kind: ControlKind,
    build: Build<C>,
    changes: Vec<Change<C>>,
    sharing: Option<Rc<dyn Any>>,
    wrap: Option<Wrap<C>>,
    mounted: Vec<Mounted>,
    value: Option<Live<ControlValue>>,
    open: Option<Live<bool>>,
    handlers: Vec<Handler>,
    limits: Option<SharedLimits>,
    notes: SharedNotes,
}

impl<C: CustomControl + 'static> Configured<C> {
    pub fn custom(kind: ControlKind, build: impl Fn(&Env) -> C + 'static) -> Self {
        Self::try_custom(kind, move |env| {
            Ok::<_, std::convert::Infallible>(build(env))
        })
    }

    pub fn try_custom<E: std::fmt::Display>(
        kind: ControlKind,
        build: impl Fn(&Env) -> Result<C, E> + 'static,
    ) -> Self {
        Self {
            kind,
            build: Rc::new(move |env| build(env).map_err(|error| error.to_string())),
            changes: Vec::new(),
            sharing: None,
            wrap: None,
            mounted: Vec::new(),
            value: None,
            open: None,
            handlers: Vec::new(),
            limits: None,
            notes: SharedNotes::default(),
        }
    }

    #[must_use]
    pub fn with(self, change: impl Fn(C) -> C + 'static) -> Self {
        self.with_env(move |control, _| change(control))
    }

    #[must_use]
    pub fn with_env(mut self, change: impl Fn(C, &Env) -> C + 'static) -> Self {
        self.changes.push(Rc::new(change));
        self
    }

    #[must_use]
    pub fn update(mut self, change: impl Fn(&mut C, &Env) + 'static) -> Self {
        let sharing = self.sharing();
        let update: Update<C> = Rc::new(change);
        sharing.updates.borrow_mut().push(update.clone());
        let reference = sharing.own();
        self.mounted.push(Box::new(move |cx, node| {
            react_update(cx, node, reference, update);
        }));
        self
    }

    #[must_use]
    pub fn control_ref(mut self, reference: &ControlRef<C>) -> Self {
        let sharing = self.sharing();
        sharing.references.borrow_mut().push(reference.clone());
        self
    }

    fn sharing(&mut self) -> Rc<Sharing<C>> {
        if let Some(sharing) = self.sharing.clone().and_then(|any| any.downcast().ok()) {
            return sharing;
        }
        let sharing = Rc::new(Sharing {
            references: RefCell::new(vec![ControlRef::new()]),
            updates: RefCell::default(),
        });
        self.wrap = Some(sharing.wrap());
        self.sharing = Some(sharing.clone());
        sharing
    }

    pub(super) fn limited(mut self, limits: SharedLimits) -> Self {
        self.limits = Some(limits);
        self
    }

    pub(super) fn change_limits(self, change: impl FnOnce(&mut Limits) -> Option<String>) -> Self {
        if let Some(limits) = &self.limits {
            let mut next = limits.get();
            if let Some(note) = change(&mut next) {
                self.notes.borrow_mut().push(note);
            }
            limits.set(next);
        }
        self
    }

    pub(super) fn with_check(self, check: impl Fn(&mut C) -> Option<String> + 'static) -> Self {
        let notes = self.notes.clone();
        self.with(move |mut control| {
            if let Some(note) = check(&mut control) {
                notes.borrow_mut().push(note);
            }
            control
        })
    }

    #[must_use]
    pub fn value<M>(mut self, value: impl IntoLive<ControlValue, M>) -> Self {
        self.value = Some(value.into_live());
        self
    }

    #[must_use]
    pub fn open(mut self, open: Binding<bool>) -> Self {
        self.open = Some(Live::Computed(Rc::new(move || open.get())));
        self.on_message(move |message| {
            if let ControlMessage::OpenChanged(value) = message {
                open.set(*value);
            }
        })
    }

    #[must_use]
    pub fn on_message(mut self, handler: impl Fn(&ControlMessage) + 'static) -> Self {
        self.handlers.push(Rc::new(handler));
        self
    }

    #[must_use]
    pub fn on_activate(self, action: impl Fn() + 'static) -> Self {
        self.on_message(move |message| {
            if *message == ControlMessage::Activated {
                action();
            }
        })
    }

    #[must_use]
    pub fn on_item(self, action: impl Fn(usize) + 'static) -> Self {
        self.on_message(move |message| {
            if let ControlMessage::ItemActivated(index) = message {
                action(*index);
            }
        })
    }

    #[must_use]
    pub fn on_command(self, action: impl Fn(CommandId) + 'static) -> Self {
        self.on_message(move |message| {
            if let ControlMessage::Command(command) = message {
                action(*command);
            }
        })
    }

    #[must_use]
    pub fn on_dismiss(self, action: impl Fn() + 'static) -> Self {
        self.on_message(move |message| {
            if *message == ControlMessage::Dismissed {
                action();
            }
        })
    }

    #[must_use]
    pub fn bind<T: Clone + PartialEq + Default + 'static>(
        self,
        binding: Binding<T>,
        to: impl Fn(T) -> ControlValue + 'static,
        from: impl Fn(&ControlValue) -> Option<T> + 'static,
    ) -> Self {
        self.value(move || to(binding.get()))
            .on_message(move |message| {
                if let ControlMessage::Changed(value) = message
                    && let Some(value) = from(value)
                {
                    binding.set(value);
                }
            })
    }
}

impl<C: CustomControl + 'static> View for Configured<C> {
    fn mount(self, cx: &mut Cx) {
        let Self {
            kind,
            build,
            changes,
            sharing: _,
            wrap,
            mounted,
            value,
            open,
            handlers,
            limits,
            notes,
        } = self;
        let build: super::control::Build = Rc::new(move |env| {
            let control = build(env)?;
            let control = changes
                .iter()
                .fold(control, |control, change| change(control, env));
            Ok(match &wrap {
                Some(wrap) => wrap(control, env),
                None => Box::new(control),
            })
        });
        let mut view = ControlView::configured(build, kind, value, open, handlers);
        view.limits = limits;
        view.notes = notes;
        let node = view.mount_node(cx);
        run_mounted(cx, node, mounted);
    }
}

fn run_mounted(cx: &mut Cx, node: NodeId, mounted: Vec<Mounted>) {
    for mounted in mounted {
        mounted(cx, node);
    }
}
