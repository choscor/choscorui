use super::View;
use super::dynamic::Dynamic;
use super::host::{Cx, InternalHandler};
use super::layout::{parent_tokens, stack_node};
use super::state::{IntoLive, Live};
use super::text::TextContent;
use super::widgets::{FieldText, Label, label, text};
use choscorui_controls::{self as controls, ControlMessage, FieldGap, FieldOrientation, FieldPart};
use choscorui_core::{
    Axis, Dirty, ItemAlign, LayoutKind, LayoutStyle, MainAlign, NodeId, SemanticAction,
    SemanticRelation, SemanticRole, SharedLayout,
};
use std::cell::Cell;
use std::rc::Rc;

pub struct Field<C> {
    label: Label,
    control: C,
    orientation: FieldOrientation,
    description: Option<Label>,
    error: Option<(Label, Live<bool>)>,
}

impl<C: View> Field<C> {
    pub fn new<M>(label: impl IntoLive<TextContent, M>, control: C) -> Self {
        Self {
            label: self::label(label),
            control,
            orientation: FieldOrientation::Vertical,
            description: None,
            error: None,
        }
    }

    #[must_use]
    pub fn orientation(mut self, orientation: FieldOrientation) -> Self {
        self.orientation = orientation;
        self
    }

    #[must_use]
    pub fn description<M>(mut self, description: impl IntoLive<TextContent, M>) -> Self {
        self.description = Some(label(description));
        self
    }

    #[must_use]
    pub fn error<M, N>(
        mut self,
        message: impl IntoLive<TextContent, M>,
        shown: impl IntoLive<bool, N>,
    ) -> Self {
        self.error = Some((label(message), shown.into_live()));
        self
    }
}

impl<C: View> View for Field<C> {
    fn mount(self, cx: &mut Cx) {
        let node = field_node(cx, self.orientation);
        let env = cx.env.clone();
        let mut inside = cx.within(node, env);
        let label = part(
            &mut inside,
            FieldText::new(FieldPart::Label, self.label.clone()),
        );
        let control = part(&mut inside, self.control)
            .into_iter()
            .find_map(|node| first_control(&inside, node));
        let description = self
            .description
            .clone()
            .map(|text| part(&mut inside, FieldText::new(FieldPart::Description, text)));
        let relations: Rc<[SemanticRelation]> = label
            .first()
            .copied()
            .map(SemanticRelation::LabelledBy)
            .into_iter()
            .chain(
                description
                    .and_then(|nodes| nodes.first().copied())
                    .map(SemanticRelation::DescribedBy),
            )
            .collect();
        let shown_error = Rc::new(Cell::new(None));
        if let Some((message, shown)) = self.error.clone() {
            let (tracked, relations) = (shown_error.clone(), relations.clone());
            inside.mount(Dynamic::new(move || {
                shown.get().then(|| ErrorText {
                    message: message.clone(),
                    node: tracked.clone(),
                    control,
                    relations: relations.clone(),
                })
            }));
        }
        if let Some(control) = control {
            inside.inner.data(control).access.relations = relations.to_vec();
            for label in &label {
                inside.inner.data(*label).internal = Some(label_press(control));
            }
            let parts = Parts {
                control,
                label,
                relations,
                error: shown_error,
            };
            describe(&mut inside, parts, self.description, self.error);
        }
    }
}

impl super::widgets_form::Label {
    pub fn target<C: View>(self, control: C) -> impl View {
        LabelFor {
            label: self.with(controls::Label::with_target),
            control,
        }
    }
}

struct LabelFor<C> {
    label: super::widgets_form::Label,
    control: C,
}

impl<C: View> View for LabelFor<C> {
    fn mount(self, cx: &mut Cx) {
        let tokens = parent_tokens(cx);
        let query = controls::StyleQuery::new(controls::ControlKind::Label, controls::Slot::Root);
        let gap = cx.inner.styles.resolve(&tokens, query).gap;
        let row = stack_node(
            cx,
            Axis::Horizontal,
            gap.into(),
            ItemAlign::Center,
            MainAlign::Start,
        );
        let env = cx.env.clone();
        let mut inside = cx.within(row, env);
        let label = part(&mut inside, self.label).first().copied();
        let control = part(&mut inside, self.control)
            .into_iter()
            .find_map(|node| first_control(&inside, node));
        if let (Some(label), Some(control)) = (label, control) {
            let relation = SemanticRelation::LabelledBy(label);
            inside.inner.data(control).access.relations.push(relation);
            inside.inner.data(label).internal = Some(label_press(control));
        }
    }
}

struct ErrorText {
    message: Label,
    node: Rc<Cell<Option<NodeId>>>,
    control: Option<NodeId>,
    relations: Rc<[SemanticRelation]>,
}

impl View for ErrorText {
    fn mount(self, cx: &mut Cx) {
        let error = part(cx, FieldText::new(FieldPart::Error, self.message))
            .first()
            .copied();
        self.node.set(error);
        if let (Some(control), Some(error)) = (self.control, error) {
            let mut relations = self.relations.to_vec();
            relations.push(SemanticRelation::DescribedBy(error));
            cx.inner.data(control).access.relations = relations;
            cx.inner.touch(control, Dirty::SEMANTICS);
        }
    }
}

fn label_press(control: NodeId) -> InternalHandler {
    Rc::new(move |inner, message| {
        if *message != ControlMessage::Activated || !inner.controls.is_enabled(control) {
            return;
        }
        inner.controls.move_focus(&mut inner.tree, Some(control));
        let toggles = inner.controls.get(control).is_some_and(|control| {
            matches!(
                control.semantics().role,
                SemanticRole::Checkbox | SemanticRole::Switch
            )
        });
        if toggles {
            inner
                .controls
                .perform(&mut inner.tree, control, SemanticAction::Activate, None);
        }
        inner.needs_paint = true;
        inner.touch(control, Dirty::SEMANTICS);
    })
}

#[inline(never)]
fn field_node(cx: &mut Cx, orientation: FieldOrientation) -> NodeId {
    let tokens = parent_tokens(cx);
    let layout = controls::Field::new(orientation).layout(&cx.inner.styles, &tokens);
    cx.node(LayoutStyle {
        kind: LayoutKind::Custom(SharedLayout::new(layout)),
        ..LayoutStyle::default()
    })
}

fn part<V: View>(cx: &mut Cx, view: V) -> Vec<NodeId> {
    let fragment = cx.inner.fragments.child(cx.fragment);
    {
        let mut part = Cx {
            inner: &mut *cx.inner,
            parent: cx.parent,
            fragment,
            scope: cx.scope,
            env: cx.env.clone(),
        };
        part.mount(view);
    }
    cx.inner.fragments.nodes(fragment)
}

fn first_control(cx: &Cx, node: NodeId) -> Option<NodeId> {
    let inner = &*cx.inner;
    if inner
        .controls
        .get(node)
        .is_some_and(|control| control.focusable())
    {
        return Some(node);
    }
    let children = inner.tree.children(node).unwrap_or(&[]).to_vec();
    children
        .into_iter()
        .find_map(|child| first_control(cx, child))
}

struct Parts {
    control: NodeId,
    label: Vec<NodeId>,
    relations: Rc<[SemanticRelation]>,
    error: Rc<Cell<Option<NodeId>>>,
}

fn describe(
    cx: &mut Cx,
    parts: Parts,
    description: Option<Label>,
    error: Option<(Label, Live<bool>)>,
) {
    let env = cx.env.clone();
    cx.react(move |inner| {
        let failed = error.as_ref().filter(|(_, shown)| shown.get());
        let invalid = failed.is_some();
        let field = [failed.map(|(message, _)| message), description.as_ref()]
            .into_iter()
            .flatten()
            .map(|content| text(content, &env))
            .reduce(|error, help| format!("{error}\n{help}"));
        let mut relations = parts.relations.to_vec();
        let shown = parts
            .error
            .get()
            .filter(|node| invalid && inner.tree.contains(*node));
        if let Some(node) = shown {
            relations.push(SemanticRelation::DescribedBy(node));
        }
        for node in parts.label.iter().chain([&parts.control]) {
            if inner.controls.is_invalid(*node) != invalid {
                let _ = inner.controls.set_invalid(&mut inner.tree, *node, invalid);
                inner.touch(*node, Dirty::PAINT);
            }
        }
        let access = &mut inner.data(parts.control).access;
        if access.invalid == invalid && access.field == field && access.relations == relations {
            return;
        }
        access.invalid = invalid;
        access.field = field;
        access.relations = relations;
        inner.touch(parts.control, Dirty::SEMANTICS);
    });
}

#[inline(never)]
fn column_node(cx: &mut Cx, gap: FieldGap) -> NodeId {
    let tokens = parent_tokens(cx);
    let spacing = gap.resolve(&cx.inner.styles, &tokens);
    stack_node(
        cx,
        Axis::Vertical,
        spacing.into(),
        ItemAlign::Stretch,
        MainAlign::Start,
    )
}

pub struct FieldSet<C> {
    legend: Label,
    description: Option<Label>,
    content: C,
}

impl<C: View> FieldSet<C> {
    pub fn new<M>(legend: impl IntoLive<TextContent, M>, content: C) -> Self {
        Self {
            legend: label(legend),
            description: None,
            content,
        }
    }

    #[must_use]
    pub fn description<M>(mut self, description: impl IntoLive<TextContent, M>) -> Self {
        self.description = Some(label(description));
        self
    }
}

impl<C: View> View for FieldSet<C> {
    fn mount(self, cx: &mut Cx) {
        let node = column_node(cx, FieldGap::Set);
        let env = cx.env.clone();
        let legend = self.legend.clone();
        cx.react(move |inner| {
            let name = text(&legend, &env);
            let access = &mut inner.data(node).access;
            if access.label.as_deref() != Some(name.as_str()) {
                access.label = Some(name);
                inner.touch(node, Dirty::SEMANTICS);
            }
        });
        let env = cx.env.clone();
        let mut inside = cx.within(node, env);
        inside.mount(FieldText::new(FieldPart::Legend, self.legend));
        if let Some(description) = self.description {
            inside.mount(FieldText::new(FieldPart::Description, description));
        }
        inside.mount(self.content);
    }
}

pub struct FieldGroup<C>(C);

impl<C: View> FieldGroup<C> {
    pub fn new(fields: C) -> Self {
        Self(fields)
    }
}

impl<C: View> View for FieldGroup<C> {
    fn mount(self, cx: &mut Cx) {
        let node = column_node(cx, FieldGap::Group);
        let env = cx.env.clone();
        cx.within(node, env).mount(self.0);
    }
}

pub struct FieldContent<C>(C);

impl<C: View> FieldContent<C> {
    pub fn new(parts: C) -> Self {
        Self(parts)
    }
}

impl<C: View> View for FieldContent<C> {
    fn mount(self, cx: &mut Cx) {
        let node = column_node(cx, FieldGap::Content);
        let env = cx.env.clone();
        cx.within(node, env).mount(self.0);
    }
}

pub struct FieldTitle(Label);

impl FieldTitle {
    pub fn new<M>(title: impl IntoLive<TextContent, M>) -> Self {
        Self(label(title))
    }
}

impl View for FieldTitle {
    fn mount(self, cx: &mut Cx) {
        cx.mount(FieldText::new(FieldPart::Title, self.0));
    }
}

#[derive(Default)]
pub struct FieldSeparator(Option<Label>);

impl FieldSeparator {
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn text<M>(mut self, text: impl IntoLive<TextContent, M>) -> Self {
        self.0 = Some(label(text));
        self
    }
}

impl View for FieldSeparator {
    fn mount(self, cx: &mut Cx) {
        let content = self
            .0
            .unwrap_or(Live::Value(TextContent::Plain(String::new())));
        cx.mount(FieldText::new(FieldPart::Separator, content));
    }
}
