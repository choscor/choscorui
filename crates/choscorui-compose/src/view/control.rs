use super::View;
use super::env::Env;
use super::host::{Cx, Handler, Inner, ViewError};
use super::limits::SharedLimits;
use super::state::{IntoLive, Live};
use choscorui_controls::{
    ControlContext, ControlEvent, ControlKind, ControlMessage, ControlValue, CustomControl,
    MeasureContext, PaintContext,
};
use choscorui_core::{
    Dirty, EventReply, Measured, NodeId, SemanticNode, SemanticRole, SemanticState, Size,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub trait CustomView: CustomControl + 'static {}

impl<T: CustomControl + 'static> CustomView for T {}

pub(crate) type Build = Rc<dyn Fn(&Env) -> Result<Box<dyn CustomControl>, String>>;

enum Source {
    Fixed(Box<dyn CustomControl>),
    Built(Build),
}

pub struct ControlView {
    source: Source,
    kind: Option<ControlKind>,
    value: Option<Live<ControlValue>>,
    open: Option<Live<bool>>,
    handlers: Vec<Handler>,
    pub(super) limits: Option<SharedLimits>,
    pub(super) notes: SharedNotes,
}

#[derive(Default)]
pub(super) struct Notes {
    fresh: Vec<String>,
    reported: Vec<String>,
}

pub(super) type SharedNotes = Rc<RefCell<Notes>>;

impl Notes {
    pub(super) fn push(&mut self, note: String) {
        self.fresh.push(note);
    }

    fn report(&mut self, inner: &mut Inner) {
        for note in std::mem::take(&mut self.fresh) {
            if !self.reported.contains(&note) {
                inner.report(ViewError::Clamped(note.clone()));
                self.reported.push(note);
            }
        }
    }
}

impl ControlView {
    pub fn new(control: impl CustomView) -> Self {
        Self::boxed(Box::new(control))
    }

    pub fn boxed(control: Box<dyn CustomControl>) -> Self {
        Self::with_source(Source::Fixed(control))
    }

    pub fn build(build: impl Fn(&Env) -> Box<dyn CustomControl> + 'static) -> Self {
        Self::try_build(move |env| Ok::<_, std::convert::Infallible>(build(env)))
    }

    pub fn try_build<E: std::fmt::Display>(
        build: impl Fn(&Env) -> Result<Box<dyn CustomControl>, E> + 'static,
    ) -> Self {
        Self::with_source(Source::Built(Rc::new(move |env| {
            build(env).map_err(|error| error.to_string())
        })))
    }

    pub(crate) fn configured(
        build: Build,
        kind: ControlKind,
        value: Option<Live<ControlValue>>,
        open: Option<Live<bool>>,
        handlers: Vec<Handler>,
    ) -> Self {
        Self {
            source: Source::Built(build),
            kind: Some(kind),
            value,
            open,
            handlers,
            limits: None,
            notes: SharedNotes::default(),
        }
    }

    fn with_source(source: Source) -> Self {
        Self {
            source,
            kind: None,
            value: None,
            open: None,
            handlers: Vec::new(),
            limits: None,
            notes: SharedNotes::default(),
        }
    }

    #[must_use]
    pub fn kind(mut self, kind: ControlKind) -> Self {
        self.kind = Some(kind);
        self
    }

    #[must_use]
    pub fn value<M>(mut self, value: impl IntoLive<ControlValue, M>) -> Self {
        self.value = Some(value.into_live());
        self
    }

    #[must_use]
    pub fn open<M>(mut self, open: impl IntoLive<bool, M>) -> Self {
        self.open = Some(open.into_live());
        self
    }

    #[must_use]
    pub fn on_message(mut self, handler: impl Fn(&ControlMessage) + 'static) -> Self {
        self.handlers.push(Rc::new(handler));
        self
    }
}

#[derive(Default)]
struct Current {
    value: RefCell<Option<ControlValue>>,
    open: Cell<Option<bool>>,
}

impl Current {
    fn restore(&self, control: &mut dyn CustomControl, time: f64) {
        if let Some(value) = &*self.value.borrow() {
            control.set_value(value);
        }
        if let Some(open) = self.open.get() {
            control.set_open(open, time);
        }
    }
}

impl View for ControlView {
    fn mount(self, cx: &mut Cx) {
        self.mount_node(cx);
    }
}

impl ControlView {
    #[inline(never)]
    pub(super) fn mount_node(self, cx: &mut Cx) -> NodeId {
        self.notes.borrow_mut().report(cx.inner);
        let current: Rc<Current> = Rc::default();
        let node = match self.source {
            Source::Fixed(control) => cx.control(control),
            Source::Built(build) => mount_built(cx, build, current.clone(), self.notes),
        };
        {
            let recorder = current.clone();
            let data = cx.inner.data(node);
            data.handlers
                .push(Rc::new(move |message: &ControlMessage| match message {
                    ControlMessage::Changed(value) => {
                        *recorder.value.borrow_mut() = Some(value.clone())
                    }
                    ControlMessage::OpenChanged(open) => recorder.open.set(Some(*open)),
                    _ => {}
                }));
            data.handlers.extend(self.handlers);
            data.kind = self.kind;
        }
        let disabled = cx.env.disabled.clone();
        cx.bind(disabled, move |inner, disabled| {
            set_enabled(inner, node, !disabled)
        });
        if let Some(value) = self.value {
            let current = current.clone();
            let limits = self.limits;
            cx.bind(value, move |inner, value| {
                let value = clamped(inner, limits.as_ref(), value);
                if current.value.borrow().as_ref() == Some(&value) {
                    return;
                }
                inner.controls.set_value(&mut inner.tree, node, &value);
                *current.value.borrow_mut() = Some(value);
                inner.touch(node, Dirty::LAYOUT.with(Dirty::SEMANTICS));
            });
        }
        if let Some(open) = self.open {
            cx.bind(open, move |inner, open| {
                if current.open.get() == Some(open) {
                    return;
                }
                inner.controls.set_open(&mut inner.tree, node, open);
                current.open.set(Some(open));
                inner.touch(node, Dirty::PAINT.with(Dirty::SEMANTICS));
            });
        }
        node
    }
}

fn mount_built(cx: &mut Cx, build: Build, current: Rc<Current>, notes: SharedNotes) -> NodeId {
    let env = cx.env.clone();
    let first: Rc<RefCell<Option<Box<dyn CustomControl>>>> = Rc::default();
    let mounted: Rc<Cell<Option<NodeId>>> = Rc::default();
    {
        let (first, mounted) = (first.clone(), mounted.clone());
        cx.react(move |inner| {
            let built = build(&env);
            notes.borrow_mut().report(inner);
            let mut control = match built {
                Ok(control) => control,
                Err(error) => {
                    inner.report(ViewError::Control(error));
                    if mounted.get().is_some() {
                        return;
                    }
                    Box::new(Placeholder)
                }
            };
            match mounted.get() {
                None => *first.borrow_mut() = Some(control),
                Some(node) => {
                    current.restore(control.as_mut(), inner.time);
                    if let Err(error) = inner.controls.replace(&mut inner.tree, node, control) {
                        inner.report(ViewError::Tree(error));
                    }
                    inner.touch(node, Dirty::LAYOUT.with(Dirty::SEMANTICS));
                }
            }
        });
    }
    let control = first.borrow_mut().take();
    let node = match control {
        Some(control) => cx.control(control),
        None => cx.parent,
    };
    mounted.set(Some(node));
    node
}

struct Placeholder;

impl CustomControl for Placeholder {
    fn measure(&mut self, _cx: &MeasureContext<'_>) -> Measured {
        Measured::new(Size::ZERO)
    }

    fn event(&mut self, _cx: &mut ControlContext<'_>, _event: &ControlEvent) -> EventReply {
        EventReply::Continue
    }

    fn paint(&self, _cx: &mut PaintContext<'_>) {}

    fn semantics(&self) -> SemanticNode {
        SemanticNode {
            role: SemanticRole::Group,
            name: String::new(),
            description: String::new(),
            value: None,
            state: SemanticState::default(),
            relations: Vec::new(),
            actions: Vec::new(),
            text: None,
        }
    }

    fn focusable(&self) -> bool {
        false
    }
}

fn clamped(inner: &mut Inner, limits: Option<&SharedLimits>, value: ControlValue) -> ControlValue {
    let Some(inside) = limits.and_then(|limits| limits.get().clamp(&value)) else {
        return value;
    };
    inner.report(ViewError::Clamped(format!(
        "the value {value:?} is outside the bounds; the view uses {inside:?}"
    )));
    inside
}

fn set_enabled(inner: &mut Inner, node: NodeId, enabled: bool) {
    if inner.controls.is_enabled(node) == enabled {
        return;
    }
    if let Err(error) = inner.controls.set_enabled(&mut inner.tree, node, enabled) {
        inner.report(ViewError::Tree(error));
    }
    inner.touch(node, Dirty::PAINT.with(Dirty::SEMANTICS));
}
