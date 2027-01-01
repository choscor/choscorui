use super::View;
use super::configured::Configured;
use super::dynamic::Dynamic;
use super::host::Cx;
use super::layout::{Alignment, parent_tokens};
use super::modifier::ViewExt;
use super::state::{IntoLive, Live};
use super::text::TextContent;
use super::widgets::{Items, Label, label, text, to_position};
use choscorui_controls as controls;
use choscorui_controls::{ControlKind, CustomControl, Slot, StyleQuery};
use choscorui_core::{
    ChildMeasure, Constraints, CustomLayout, Dirty, LayoutDirection, LayoutKind, LayoutStyle,
    NodeId, Point, Rect, SemanticRole, SharedLayout, Size,
};
use std::rc::Rc;

fn holder<T: CustomControl + 'static, V: View>(
    cx: &mut Cx,
    control: Configured<T>,
    child: V,
) -> Option<NodeId> {
    let fragment = cx.inner.fragments.child(cx.fragment);
    {
        let mut part = Cx {
            inner: &mut *cx.inner,
            parent: cx.parent,
            fragment,
            scope: cx.scope,
            env: cx.env.clone(),
        };
        part.mount(control);
    }
    let node = cx.inner.fragments.nodes(fragment).first().copied()?;
    cx.inner.set_style(
        node,
        LayoutStyle {
            kind: LayoutKind::Overlay,
            ..LayoutStyle::default()
        },
    );
    cx.inner.data(node).child_align = Some(Alignment::FILL.items());
    let env = cx.env.clone();
    cx.within(node, env).mount(child);
    cx.inner.children_changed(node);
    Some(node)
}

impl super::widgets::AspectRatio {
    pub fn wrap<M, V: View>(
        name: impl IntoLive<TextContent, M>,
        ratio: f64,
        child: V,
    ) -> impl View {
        Wrap {
            control: Self::new(name, ratio),
            ratio,
            child,
        }
    }
}

struct Wrap<V> {
    control: super::widgets::AspectRatio,
    ratio: f64,
    child: V,
}

impl<V: View> View for Wrap<V> {
    fn mount(self, cx: &mut Cx) {
        let tokens = parent_tokens(cx);
        let ratio = if self.ratio.is_finite() && self.ratio > 0.0 {
            self.ratio
        } else {
            1.0
        };
        let fit = AspectFit {
            ratio,
            unbounded: tokens.spacing * 112.0,
        };
        let outer = cx.node(LayoutStyle {
            kind: LayoutKind::Custom(SharedLayout::new(fit)),
            shrink: true,
            ..LayoutStyle::default()
        });
        let env = cx.env.clone();
        let Some(node) = holder(&mut cx.within(outer, env), self.control, self.child) else {
            return;
        };
        let style = cx.inner.styles.resolve(
            &tokens,
            StyleQuery::new(ControlKind::AspectRatio, Slot::Root),
        );
        let data = cx.inner.data(node);
        data.decor.corners = Some(style.radius);
        data.decor.clip = true;
    }
}

struct AspectFit {
    ratio: f64,
    unbounded: f64,
}

impl AspectFit {
    fn fit(&self, max: Size) -> Size {
        let width = match (max.width.is_finite(), max.height.is_finite()) {
            (true, true) => max.width.min(max.height * self.ratio),
            (true, false) => max.width,
            (false, true) => max.height * self.ratio,
            (false, false) => self.unbounded,
        };
        Size::new(width, width / self.ratio)
    }
}

impl CustomLayout for AspectFit {
    fn layout(
        &self,
        space: Constraints,
        _direction: LayoutDirection,
        children: &mut dyn ChildMeasure,
    ) -> (Size, Vec<Rect>) {
        let size = space.constrain(self.fit(space.max));
        let inner = self.fit(size);
        let origin = Point::new(
            (size.width - inner.width) / 2.0,
            (size.height - inner.height) / 2.0,
        );
        let rects = (0..children.len())
            .map(|index| {
                children.measure(index, Constraints::tight(inner));
                Rect::new(origin, inner)
            })
            .collect();
        (size, rects)
    }
}

pub struct GroupBox<C> {
    title: Label,
    members: C,
}

impl<C: View> GroupBox<C> {
    pub fn new<M>(title: impl IntoLive<TextContent, M>, members: C) -> Self {
        Self {
            title: label(title),
            members,
        }
    }
}

impl<C: View> View for GroupBox<C> {
    fn mount(self, cx: &mut Cx) {
        let tokens = parent_tokens(cx);
        let layout = controls::GroupBox::layout(&cx.inner.styles, &tokens);
        let node = cx.node(LayoutStyle {
            kind: LayoutKind::Custom(SharedLayout::new(layout)),
            ..LayoutStyle::default()
        });
        let (title, env) = (self.title.clone(), cx.env.clone());
        cx.react(move |inner| {
            let access = &mut inner.data(node).access;
            access.role = Some(SemanticRole::Group);
            access.label = Some(text(&title, &env));
            inner.touch(node, Dirty::SEMANTICS);
        });
        let title = self.title;
        let card = Configured::custom(ControlKind::Card, move |env| {
            controls::GroupBox::hosted(text(&title, env))
        })
        .accessibility_hidden(true);
        let env = cx.env.clone();
        let mut inside = cx.within(node, env);
        inside.mount(card);
        inside.mount(self.members);
    }
}

pub struct StackedContainer<F> {
    name: Label,
    titles: Rc<dyn Items<String>>,
    current: Live<usize>,
    page: F,
}

impl<F, V> StackedContainer<F>
where
    F: Fn(usize) -> V + 'static,
    V: View,
{
    pub fn new<M, N>(
        name: impl IntoLive<TextContent, M>,
        titles: impl Items<String>,
        current: impl IntoLive<usize, N>,
        page: F,
    ) -> Self {
        Self {
            name: label(name),
            titles: Rc::new(titles),
            current: current.into_live(),
            page,
        }
    }
}

impl<F, V> View for StackedContainer<F>
where
    F: Fn(usize) -> V + 'static,
    V: View,
{
    fn mount(self, cx: &mut Cx) {
        let (name, titles) = (self.name, self.titles);
        let control = Configured::try_custom(ControlKind::Card, move |env| {
            let titles = titles.items(env);
            controls::StackedContainer::hosted(text(&name, env), titles.len(), 0)
                .map(|stack| stack.with_titles(titles))
        })
        .value(self.current.clone().map(to_position));
        let (current, page) = (self.current, self.page);
        holder(cx, control, Dynamic::new(move || page(current.get())));
    }
}
